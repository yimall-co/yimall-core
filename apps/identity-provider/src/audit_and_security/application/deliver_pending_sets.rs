//! Entrega push de los SETs firmados (US-019, FR-058 a FR-060, FR-068, BR-017).
//!
//! El envío HTTP es externo y **nunca** ocurre dentro de la transacción de la
//! generación: ésta solo deja el SET pendiente. Este caso de uso toma los SETs
//! firmados y pendientes de streams `enabled` con entrega push, los **arrienda**
//! (dos ejecutores no envían el mismo), los envía y anota el resultado:
//!
//! - 202 confirma: el SET pasa a entregado y se audita (FR-058, FR-068);
//! - cualquier otro resultado se reintenta a 1 s duplicando hasta 5 minutos
//!   (FR-059), sin pasar de las 24 horas desde la generación;
//! - a las 24 horas exactas sin confirmar se descarta con motivo
//!   `push_window_elapsed` y se audita (FR-060, FR-068).
//!
//! Un SET firmado cuyo stream dejó de ser push o de estar `enabled` **no se
//! envía** y tampoco se descarta aquí (la SPEC no define el caso: ver duda de
//! T-06); si el stream vuelve, se entrega o se descarta por plazo. Quien
//! arranque el proceso (T-07) invoca [`DeliverPendingSets::run_once`]
//! periódicamente; aquí no hay temporizador.

use std::sync::Arc;

use super::ports::{
	Clock, PendingSetStore, SetPushSender, StreamAuditKind, StreamAuditTrail, StreamQueries,
};
use super::stream_audit::emit_set;
use crate::audit_and_security::domain::{DeliveryMethod, SetDiscardReason, StreamStatus};
use crate::shared_kernel::DomainError;

/// Resultado de una pasada.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PushReport {
	/// Envíos intentados.
	pub attempted: u32,
	/// Confirmados con 202.
	pub delivered: u32,
	/// No confirmados: quedan reprogramados (FR-059).
	pub failed: u32,
	/// Descartados por agotar las 24 horas (FR-060).
	pub discarded: u32,
	/// Tomados pero no enviados porque su stream ya no es push `enabled`.
	pub skipped: u32,
	/// Resultados que no se pudieron anotar; se retoman al vencer su
	/// arrendamiento.
	pub unrecorded: u32,
}

pub struct DeliverPendingSets {
	store: Arc<dyn PendingSetStore>,
	streams: Arc<dyn StreamQueries>,
	sender: Arc<dyn SetPushSender>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl DeliverPendingSets {
	pub fn new(
		store: Arc<dyn PendingSetStore>,
		streams: Arc<dyn StreamQueries>,
		sender: Arc<dyn SetPushSender>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			store,
			streams,
			sender,
			audit,
			clock,
		}
	}

	/// Una pasada: hasta `limit` SETs debidos ahora.
	pub async fn run_once(&self, limit: u32) -> Result<PushReport, DomainError> {
		let claimed = self.store.claim_push_due(self.clock.now(), limit).await?;
		let mut report = PushReport::default();
		for mut set in claimed {
			let now = self.clock.now();
			if set.push_window_elapsed(now) {
				if set
					.discard(SetDiscardReason::PushWindowElapsed, now)
					.is_ok()
				{
					if self.store.save(&set).await.is_ok() {
						report.discarded += 1;
						emit_set(
							self.audit.as_ref(),
							StreamAuditKind::SetDiscardedPushWindow,
							set.client_id(),
							set.jti().as_str(),
							now,
						)
						.await;
					} else {
						report.unrecorded += 1;
						eprintln!("audit-and-security: no se pudo anotar el descarte de un SET");
					}
				}
				continue;
			}
			// El stream pudo cambiar entre el arrendamiento y ahora.
			let stream = self.streams.find(set.client_id()).await.ok().flatten();
			let target = stream.as_ref().filter(|stream| {
				stream.status() == StreamStatus::Enabled
					&& stream.delivery().method() == DeliveryMethod::Push
			});
			let (Some(endpoint), Some(jws)) = (
				target.and_then(|stream| stream.delivery().endpoint()),
				set.jws().map(str::to_owned),
			) else {
				report.skipped += 1;
				continue;
			};
			let outcome = self.sender.push(endpoint, &jws).await;
			let after = self.clock.now();
			report.attempted += 1;
			let confirmed = outcome.is_ok();
			let recorded = if confirmed {
				set.mark_delivered(after)
			} else {
				set.record_push_failure(after)
			};
			if recorded.is_ok() && self.store.save(&set).await.is_ok() {
				if confirmed {
					report.delivered += 1;
					emit_set(
						self.audit.as_ref(),
						StreamAuditKind::SetPushDelivered,
						set.client_id(),
						set.jti().as_str(),
						after,
					)
					.await;
				} else {
					report.failed += 1;
				}
			} else {
				// Sin anotar: el arrendamiento vence y otra pasada lo retoma
				// (al menos una vez).
				report.unrecorded += 1;
				eprintln!("audit-and-security: no se pudo anotar el resultado de un envío push");
			}
		}
		Ok(report)
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Mutex;

	use async_trait::async_trait;

	use super::*;
	use crate::audit_and_security::application::ports::{SetPushError, UnitOfWork};
	use crate::audit_and_security::domain::{
		ClientId, Delivery, DeliveryEndpoint, DeliveryMethod, Jti, PendingSet, RequestedEvents,
		SET_DELIVERY_LEASE_SECS, SET_PUSH_WINDOW_SECS, SecurityEventToken, SetEnvelope, SetState,
		SignalType, Stream, Subject,
	};
	use crate::audit_and_security::infrastructure::memory::{
		InMemoryStore, ManualClock, RecordingAuditTrail,
	};
	use crate::shared_kernel::Timestamp;

	const T0: i64 = 1_800_000_000;
	const ENDPOINT: &str = "https://fletes.co/ssf/receptor?token=abc";

	/// Receptor guionado: responde lo que se le indique y anota los envíos.
	struct ScriptedSender {
		result: Mutex<Result<(), SetPushError>>,
		calls: Mutex<Vec<(String, String, i64)>>,
		clock: Arc<ManualClock>,
	}

	impl ScriptedSender {
		fn set_result(&self, result: Result<(), SetPushError>) {
			*self.result.lock().unwrap() = result;
		}

		fn calls(&self) -> Vec<(String, String, i64)> {
			self.calls.lock().unwrap().clone()
		}
	}

	#[async_trait]
	impl SetPushSender for ScriptedSender {
		async fn push(&self, endpoint: &DeliveryEndpoint, jws: &str) -> Result<(), SetPushError> {
			self.calls.lock().unwrap().push((
				endpoint.as_str().to_owned(),
				jws.to_owned(),
				self.clock.now().epoch_secs(),
			));
			*self.result.lock().unwrap()
		}
	}

	struct Fixture {
		store: InMemoryStore,
		clock: Arc<ManualClock>,
		audit: Arc<RecordingAuditTrail>,
		sender: Arc<ScriptedSender>,
		delivery: DeliverPendingSets,
	}

	fn fixture() -> Fixture {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let audit = Arc::new(RecordingAuditTrail::new());
		let sender = Arc::new(ScriptedSender {
			result: Mutex::new(Ok(())),
			calls: Mutex::new(Vec::new()),
			clock: clock.clone(),
		});
		let delivery = DeliverPendingSets::new(
			Arc::new(store.clone()),
			Arc::new(store.clone()),
			sender.clone(),
			audit.clone(),
			clock.clone(),
		);
		Fixture {
			store,
			clock,
			audit,
			sender,
			delivery,
		}
	}

	async fn add_stream(store: &InMemoryStore, client: &str, push: bool) -> Stream {
		let delivery = if push {
			Delivery::new(
				DeliveryMethod::Push,
				Some(DeliveryEndpoint::parse(ENDPOINT).unwrap()),
			)
		} else {
			Delivery::new(DeliveryMethod::Poll, None)
		}
		.unwrap();
		let stream = Stream::create(
			ClientId::parse(client).unwrap(),
			delivery,
			RequestedEvents::parse(["session-revoked"]).unwrap(),
			Timestamp::from_epoch_secs(T0),
		);
		let mut tx = UnitOfWork::begin(store).await.unwrap();
		assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
		tx.commit().await.unwrap();
		stream
	}

	/// SET generado en `at`; firmado si `signed`.
	async fn put(store: &InMemoryStore, jti: &str, client: &str, at: i64, signed: bool) {
		let token = SecurityEventToken::signal(
			SetEnvelope {
				issuer: "https://idp.yimall.co",
				jti: Jti::parse(jti).unwrap(),
				audience: ClientId::parse(client).unwrap(),
				issued_at: Timestamp::from_epoch_secs(at),
			},
			SignalType::SessionRevoked,
			&Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
			Timestamp::from_epoch_secs(at),
			&[],
		)
		.unwrap();
		let mut set = PendingSet::issue(&token, Timestamp::from_epoch_secs(at));
		if signed {
			set.attach_signature(format!("jws.{jti}.sig")).unwrap();
		}
		let mut tx = UnitOfWork::begin(store).await.unwrap();
		tx.pending_sets().insert(&set).await.unwrap();
		tx.commit().await.unwrap();
	}

	async fn find(store: &InMemoryStore, jti: &str) -> PendingSet {
		PendingSetStore::find(store, &Jti::parse(jti).unwrap())
			.await
			.unwrap()
			.unwrap()
	}

	// FR-058: POST del JWS al endpoint configurado; 202 lo da por entregado y
	// se audita (FR-068)
	#[tokio::test]
	async fn fr058_a_202_delivers_the_set_and_audits_it() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "j1", "app-fletes", T0, true).await;
		let report = f.delivery.run_once(10).await.unwrap();
		assert_eq!(
			report,
			PushReport {
				attempted: 1,
				delivered: 1,
				..PushReport::default()
			}
		);
		assert_eq!(
			f.sender.calls(),
			vec![(ENDPOINT.to_owned(), "jws.j1.sig".to_owned(), T0)]
		);
		let set = find(&f.store, "j1").await;
		assert_eq!(set.state(), SetState::Delivered);
		assert_eq!(set.resolved_at().unwrap().epoch_secs(), T0);
		let events = f.audit.events();
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].kind, StreamAuditKind::SetPushDelivered);
		assert_eq!(events[0].jti.as_deref(), Some("j1"));
		assert_eq!(events[0].client_id.as_str(), "app-fletes");
		// entregado: otra pasada no lo reenvía
		f.clock.advance_secs(1000);
		assert_eq!(
			f.delivery.run_once(10).await.unwrap(),
			PushReport::default()
		);
		assert_eq!(f.sender.calls().len(), 1);
	}

	// FR-058/FR-059: cualquier resultado distinto de 202 reintenta
	#[tokio::test]
	async fn fr059_every_unconfirmed_outcome_keeps_the_set_pending() {
		for error in [
			SetPushError::Rejected,
			SetPushError::TimedOut,
			SetPushError::Unreachable,
			SetPushError::BlockedDestination,
		] {
			let f = fixture();
			add_stream(&f.store, "app-fletes", true).await;
			put(&f.store, "j1", "app-fletes", T0, true).await;
			f.sender.set_result(Err(error));
			let report = f.delivery.run_once(10).await.unwrap();
			assert_eq!(
				(report.attempted, report.failed, report.delivered),
				(1, 1, 0)
			);
			let set = find(&f.store, "j1").await;
			assert_eq!(set.state(), SetState::Pending);
			assert_eq!(set.delivery_attempts(), 1);
			assert!(f.audit.events().is_empty());
		}
	}

	// FR-059: 1 s, 2 s, 4 s … hasta 5 minutos; no se envía antes de tiempo
	#[tokio::test]
	async fn fr059_retries_back_off_from_one_second_up_to_five_minutes() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "j1", "app-fletes", T0, true).await;
		f.sender.set_result(Err(SetPushError::Rejected));
		f.delivery.run_once(10).await.unwrap();
		let mut expected = vec![T0];
		let mut gaps = Vec::new();
		for _ in 0..11 {
			let next = find(&f.store, "j1")
				.await
				.next_delivery_attempt_at()
				.unwrap();
			gaps.push(next.epoch_secs() - f.clock.now().epoch_secs());
			// un segundo antes todavía no es debido
			f.clock
				.set(Timestamp::from_epoch_secs(next.epoch_secs() - 1));
			assert_eq!(f.delivery.run_once(10).await.unwrap().attempted, 0);
			f.clock.set(next);
			assert_eq!(f.delivery.run_once(10).await.unwrap().attempted, 1);
			expected.push(next.epoch_secs());
		}
		assert_eq!(gaps, [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
		let sent: Vec<i64> = f.sender.calls().iter().map(|call| call.2).collect();
		assert_eq!(sent, expected);
	}

	// El arrendamiento evita el doble envío y vence si el ejecutor muere
	#[tokio::test]
	async fn two_executors_do_not_send_the_same_set_and_the_lease_expires() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "j1", "app-fletes", T0, true).await;
		// otro ejecutor lo tomó y no terminó
		let taken = f.store.claim_push_due(f.clock.now(), 10).await.unwrap();
		assert_eq!(taken.len(), 1);
		assert_eq!(
			f.delivery.run_once(10).await.unwrap(),
			PushReport::default()
		);
		assert!(f.sender.calls().is_empty());
		f.clock.advance_secs(SET_DELIVERY_LEASE_SECS - 1);
		assert_eq!(f.delivery.run_once(10).await.unwrap().attempted, 0);
		f.clock.advance_secs(1);
		assert_eq!(f.delivery.run_once(10).await.unwrap().delivered, 1);
	}

	// FR-060: antes de las 24 h se sigue enviando; a las 24 h exactas se
	// descarta con motivo y se audita, sin llamar al receptor
	#[tokio::test]
	async fn fr060_the_set_is_discarded_at_exactly_24_hours_and_audited() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "j1", "app-fletes", T0, true).await;
		f.sender.set_result(Err(SetPushError::Rejected));
		f.clock
			.set(Timestamp::from_epoch_secs(T0 + SET_PUSH_WINDOW_SECS - 1));
		let report = f.delivery.run_once(10).await.unwrap();
		assert_eq!((report.attempted, report.discarded), (1, 0));
		assert_eq!(f.sender.calls().len(), 1);
		// el reintento quedó fijado justo al fin del plazo
		let next = find(&f.store, "j1")
			.await
			.next_delivery_attempt_at()
			.unwrap();
		assert_eq!(next.epoch_secs(), T0 + SET_PUSH_WINDOW_SECS);
		f.clock.set(next);
		let report = f.delivery.run_once(10).await.unwrap();
		assert_eq!(
			(report.attempted, report.discarded, report.delivered),
			(0, 1, 0)
		);
		assert_eq!(f.sender.calls().len(), 1, "no se envía tras el plazo");
		let set = find(&f.store, "j1").await;
		assert_eq!(set.state(), SetState::Discarded);
		assert_eq!(
			set.discard_reason(),
			Some(SetDiscardReason::PushWindowElapsed)
		);
		let events = f.audit.events();
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].kind, StreamAuditKind::SetDiscardedPushWindow);
		assert_eq!(events[0].jti.as_deref(), Some("j1"));
		assert_eq!(events[0].at.epoch_secs(), T0 + SET_PUSH_WINDOW_SECS);
	}

	// FR-051/FR-070: solo streams push enabled; los demás no se envían ni se
	// descartan aquí
	#[tokio::test]
	async fn only_signed_sets_of_enabled_push_streams_are_sent() {
		let f = fixture();
		add_stream(&f.store, "app-poll", false).await;
		add_stream(&f.store, "app-pausa", true).await;
		add_stream(&f.store, "app-sin-firma", true).await;
		put(&f.store, "poll", "app-poll", T0, true).await;
		put(&f.store, "pausa", "app-pausa", T0, true).await;
		put(&f.store, "sin-firma", "app-sin-firma", T0, false).await;
		put(&f.store, "sin-stream", "app-huerfano", T0, true).await;
		// pausar el stream de app-pausa
		let mut tx = UnitOfWork::begin(&f.store).await.unwrap();
		let mut stream = tx
			.streams()
			.lock_by_client(&ClientId::parse("app-pausa").unwrap())
			.await
			.unwrap()
			.unwrap();
		stream
			.request_status(StreamStatus::Paused, f.clock.now())
			.unwrap();
		tx.streams().save(&stream).await.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(
			f.delivery.run_once(10).await.unwrap(),
			PushReport::default()
		);
		assert!(f.sender.calls().is_empty());
		for jti in ["poll", "pausa", "sin-firma", "sin-stream"] {
			assert_eq!(
				find(&f.store, jti).await.state(),
				SetState::Pending,
				"{jti}"
			);
		}
		// al reanudar el stream, se entrega
		let mut tx = UnitOfWork::begin(&f.store).await.unwrap();
		let mut stream = tx
			.streams()
			.lock_by_client(&ClientId::parse("app-pausa").unwrap())
			.await
			.unwrap()
			.unwrap();
		stream
			.request_status(StreamStatus::Enabled, f.clock.now())
			.unwrap();
		tx.streams().save(&stream).await.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(f.delivery.run_once(10).await.unwrap().delivered, 1);
		assert_eq!(f.sender.calls().len(), 1);
		assert_eq!(f.sender.calls()[0].1, "jws.pausa.sig");
	}

	// Una pasada respeta el límite y va del más antiguo al más reciente
	#[tokio::test]
	async fn a_pass_honours_the_limit_oldest_first() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "nuevo", "app-fletes", T0 - 5, true).await;
		put(&f.store, "viejo", "app-fletes", T0 - 50, true).await;
		put(&f.store, "medio", "app-fletes", T0 - 20, true).await;
		assert_eq!(f.delivery.run_once(2).await.unwrap().delivered, 2);
		let sent: Vec<String> = f.sender.calls().into_iter().map(|c| c.1).collect();
		assert_eq!(sent, ["jws.viejo.sig", "jws.medio.sig"]);
		assert_eq!(f.delivery.run_once(2).await.unwrap().delivered, 1);
	}

	// Un destino caído de auditoría no deshace la entrega
	#[tokio::test]
	async fn a_failing_audit_trail_does_not_undo_the_delivery() {
		let f = fixture();
		add_stream(&f.store, "app-fletes", true).await;
		put(&f.store, "j1", "app-fletes", T0, true).await;
		f.audit.fail_from_now();
		assert_eq!(f.delivery.run_once(10).await.unwrap().delivered, 1);
		assert_eq!(find(&f.store, "j1").await.state(), SetState::Delivered);
	}
}
