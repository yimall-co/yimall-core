//! Firma de los SETs pendientes con reintentos (FR-049, FR-068, BR-025).
//!
//! La generación de un SET (en la transacción de la ingesta) solo guarda los
//! claims: un fallo de `key-management` o del almacenamiento no pierde la
//! señal, que queda **pendiente de firma**. Aquí se firma y se reintenta:
//!
//! - política mínima (BR-025): reintento desde 1 s, duplicando hasta 5
//!   minutos, **dentro de las 24 horas** siguientes a la generación; pasado
//!   ese plazo el SET se descarta (`emission_exhausted`) y se audita
//!   (FR-068);
//! - quien arranque el proceso invoca [`SetSigning::run_once`] periódicamente
//!   (T-07); además se invoca tras confirmar cada ingesta que generó SETs.
//!
//! Varios ejecutores pueden correr a la vez: el almacén **arrienda** cada SET
//! que entrega, así que no se firma dos veces el mismo.

use std::sync::Arc;

use super::ports::{Clock, PendingSetStore, SetSigner, StreamAuditKind, StreamAuditTrail};
use super::stream_audit::emit_set;
use crate::audit_and_security::domain::SetDiscardReason;
use crate::shared_kernel::DomainError;

/// Cuántos SETs toma cada pasada.
const BATCH: u32 = 50;

/// Resultado de una pasada.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SigningReport {
	/// SETs firmados.
	pub signed: u32,
	/// Firmas fallidas que quedan reprogramadas.
	pub retried: u32,
	/// SETs descartados por agotar las 24 horas.
	pub discarded: u32,
}

pub struct SetSigning {
	store: Arc<dyn PendingSetStore>,
	signer: Arc<dyn SetSigner>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl SetSigning {
	pub fn new(
		store: Arc<dyn PendingSetStore>,
		signer: Arc<dyn SetSigner>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			store,
			signer,
			audit,
			clock,
		}
	}

	/// Firma los SETs debidos. Un fallo de firma de un SET no detiene a los
	/// demás; un fallo del almacenamiento sí (se reintentará en la próxima
	/// pasada, el SET ya está guardado).
	pub async fn run_once(&self) -> Result<SigningReport, DomainError> {
		let now = self.clock.now();
		let mut report = SigningReport::default();
		for mut set in self.store.claim_unsigned_due(now, BATCH).await? {
			if set.emission_expired(now) {
				if set
					.discard(SetDiscardReason::EmissionExhausted, now)
					.is_ok()
				{
					self.store.save(&set).await?;
					report.discarded += 1;
					emit_set(
						self.audit.as_ref(),
						StreamAuditKind::SetDiscardedEmissionExhausted,
						set.client_id(),
						set.jti().as_str(),
						now,
					)
					.await;
				}
				continue;
			}
			let signed = match self.signer.sign(set.claims().as_bytes()).await {
				Ok(jws) => set.attach_signature(jws).is_ok(),
				Err(_) => false,
			};
			if signed {
				report.signed += 1;
			} else if set.record_sign_failure(now).is_ok() {
				report.retried += 1;
			} else {
				continue;
			}
			self.store.save(&set).await?;
		}
		Ok(report)
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Mutex;

	use async_trait::async_trait;

	use super::*;
	use crate::audit_and_security::application::ports::SetSignError;
	use crate::audit_and_security::domain::{
		ClientId, Jti, PendingSet, SET_EMISSION_WINDOW_SECS, SecurityEventToken, SetEnvelope,
		SetState, SignalType, Subject,
	};
	use crate::audit_and_security::infrastructure::memory::{
		InMemoryStore, ManualClock, RecordingAuditTrail,
	};
	use crate::shared_kernel::Timestamp;

	const T0: i64 = 1_800_000_000;

	/// Firmador que falla mientras `up` sea falso.
	struct FlakySigner {
		up: Mutex<bool>,
		calls: Mutex<u32>,
	}

	impl FlakySigner {
		fn new(up: bool) -> Arc<Self> {
			Arc::new(Self {
				up: Mutex::new(up),
				calls: Mutex::new(0),
			})
		}

		fn set_up(&self, up: bool) {
			*self.up.lock().unwrap() = up;
		}

		fn calls(&self) -> u32 {
			*self.calls.lock().unwrap()
		}
	}

	#[async_trait]
	impl SetSigner for FlakySigner {
		async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
			*self.calls.lock().unwrap() += 1;
			if *self.up.lock().unwrap() {
				Ok(format!("jws.{}.sig", claims.len()))
			} else {
				Err(SetSignError)
			}
		}
	}

	struct Fixture {
		store: InMemoryStore,
		clock: Arc<ManualClock>,
		audit: Arc<RecordingAuditTrail>,
		signer: Arc<FlakySigner>,
		signing: SetSigning,
	}

	fn fixture(signer_up: bool) -> Fixture {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let audit = Arc::new(RecordingAuditTrail::new());
		let signer = FlakySigner::new(signer_up);
		let signing = SetSigning::new(
			Arc::new(store.clone()),
			signer.clone(),
			audit.clone(),
			clock.clone(),
		);
		Fixture {
			store,
			clock,
			audit,
			signer,
			signing,
		}
	}

	async fn put(store: &InMemoryStore, jti: &str) -> PendingSet {
		let token = SecurityEventToken::signal(
			SetEnvelope {
				issuer: "https://idp.yimall.co",
				jti: Jti::parse(jti).unwrap(),
				audience: ClientId::parse("app").unwrap(),
				issued_at: Timestamp::from_epoch_secs(T0),
			},
			SignalType::SessionRevoked,
			&Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
			Timestamp::from_epoch_secs(T0),
			&[],
		)
		.unwrap();
		let set = PendingSet::issue(&token, Timestamp::from_epoch_secs(T0));
		let mut tx = crate::audit_and_security::application::ports::UnitOfWork::begin(store)
			.await
			.unwrap();
		tx.pending_sets().insert(&set).await.unwrap();
		tx.commit().await.unwrap();
		set
	}

	async fn find(store: &InMemoryStore, jti: &str) -> PendingSet {
		PendingSetStore::find(store, &Jti::parse(jti).unwrap())
			.await
			.unwrap()
			.unwrap()
	}

	// FR-049: se firma y queda lista para entregar
	#[tokio::test]
	async fn a_due_set_is_signed_and_becomes_deliverable() {
		let f = fixture(true);
		put(&f.store, "j1").await;
		let report = f.signing.run_once().await.unwrap();
		assert_eq!(
			report,
			SigningReport {
				signed: 1,
				retried: 0,
				discarded: 0
			}
		);
		assert!(
			find(&f.store, "j1")
				.await
				.jws()
				.unwrap()
				.starts_with("jws.")
		);
		// ya firmado: otra pasada no lo toca
		f.signing.run_once().await.unwrap();
		assert_eq!(f.signer.calls(), 1);
	}

	// BR-025: el fallo no pierde el SET; reintenta con 1 s, 2 s, 4 s...
	#[tokio::test]
	async fn br025_a_signing_failure_keeps_the_set_and_backs_off() {
		let f = fixture(false);
		put(&f.store, "j1").await;
		assert_eq!(f.signing.run_once().await.unwrap().retried, 1);
		let set = find(&f.store, "j1").await;
		assert!(set.jws().is_none());
		assert_eq!(set.state(), SetState::Pending);
		assert_eq!(set.next_sign_attempt_at().epoch_secs(), T0 + 1);
		// aún no es debido: ni se llama al firmador
		assert_eq!(
			f.signing.run_once().await.unwrap(),
			SigningReport::default()
		);
		assert_eq!(f.signer.calls(), 1);
		f.clock.advance_secs(1);
		f.signing.run_once().await.unwrap();
		assert_eq!(
			find(&f.store, "j1")
				.await
				.next_sign_attempt_at()
				.epoch_secs(),
			T0 + 1 + 2
		);
		// recuperado el firmador, el SET se firma y se conserva
		f.signer.set_up(true);
		f.clock.advance_secs(2);
		assert_eq!(f.signing.run_once().await.unwrap().signed, 1);
		assert!(find(&f.store, "j1").await.jws().is_some());
	}

	// BR-025, FR-068: agotadas las 24 horas se descarta y se audita
	#[tokio::test]
	async fn br025_after_24_hours_the_set_is_discarded_and_audited() {
		let f = fixture(false);
		put(&f.store, "j1").await;
		f.signing.run_once().await.unwrap();
		f.clock.advance_secs(SET_EMISSION_WINDOW_SECS - 1);
		// un segundo antes del plazo todavía reintenta
		assert_eq!(f.signing.run_once().await.unwrap().retried, 1);
		f.clock.advance_secs(300);
		let report = f.signing.run_once().await.unwrap();
		assert_eq!(report.discarded, 1);
		let set = find(&f.store, "j1").await;
		assert_eq!(set.state(), SetState::Discarded);
		assert_eq!(
			set.discard_reason(),
			Some(SetDiscardReason::EmissionExhausted)
		);
		let events = f.audit.events();
		assert_eq!(events.len(), 1);
		assert_eq!(
			events[0].kind,
			StreamAuditKind::SetDiscardedEmissionExhausted
		);
		assert_eq!(events[0].jti.as_deref(), Some("j1"));
		assert_eq!(events[0].client_id.as_str(), "app");
		// descartado: no se vuelve a tocar
		f.clock.advance_secs(1000);
		assert_eq!(
			f.signing.run_once().await.unwrap(),
			SigningReport::default()
		);
	}

	// Entrega al menos una vez: el arrendamiento evita firmar dos veces a la vez
	#[tokio::test]
	async fn a_taken_set_is_leased_so_a_second_runner_skips_it() {
		let f = fixture(true);
		put(&f.store, "j1").await;
		let now = Timestamp::from_epoch_secs(T0);
		let taken = PendingSetStore::claim_unsigned_due(&f.store, now, 10)
			.await
			.unwrap();
		assert_eq!(taken.len(), 1);
		assert!(
			PendingSetStore::claim_unsigned_due(&f.store, now, 10)
				.await
				.unwrap()
				.is_empty()
		);
		// si el ejecutor muere, pasado el arrendamiento otro lo retoma
		f.clock.advance_secs(31);
		assert_eq!(f.signing.run_once().await.unwrap().signed, 1);
	}
}
