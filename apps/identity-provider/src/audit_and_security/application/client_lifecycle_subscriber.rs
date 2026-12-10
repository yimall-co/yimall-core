//! Efectos del ciclo de vida del cliente en su stream (US-021, FR-063 a
//! FR-067, FR-072, FR-073, BR-018, BR-027).
//!
//! Suscriptor del outbox de `client-registry`. **`client-registry` no
//! publica hoy estos avisos** (decisión 2: no se modifica): los tipos de
//! evento de entrada **no se inventan**; el suscriptor recibe la lista
//! aprobada por construcción ([`ClientLifecycleTypes`]), igual que
//! [`ApprovedTypes`](super::ApprovedTypes) en T-01/T-02, y vacía por omisión.
//! El `client_id` se lee de la clave de primer nivel `client_id` de la carga
//! (mismo supuesto provisional de la decisión 13).

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::ports::{AuditActor, Clock, StreamAuditKind, StreamAuditTrail, UnitOfWork};
use super::stream_audit::{emit, kind_for_status};
use crate::audit_and_security::domain::ClientId;
use crate::outbox::{OutboxMessage, OutboxSubscriber, SubscriberError};
use crate::shared_kernel::DomainError;

/// Contexto que avisa, como actor de auditoría (FR-069).
const NOTICE_CONTEXT: &str = "client-registry";

/// Qué le pasó al cliente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleNotice {
	Suspended,
	Reactivated,
	Revoked,
	Deleted,
}

/// Tipos de evento de `client-registry` aprobados para cada aviso. Un tipo
/// que figure en más de una lista se interpreta por este orden: suspendido,
/// reactivado, revocado, eliminado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientLifecycleTypes {
	suspended: HashSet<String>,
	reactivated: HashSet<String>,
	revoked: HashSet<String>,
	deleted: HashSet<String>,
}

impl ClientLifecycleTypes {
	/// Sin ningún tipo aprobado: el suscriptor no hace nada.
	pub fn none() -> Self {
		Self::default()
	}

	pub fn new<'a>(
		suspended: impl IntoIterator<Item = &'a str>,
		reactivated: impl IntoIterator<Item = &'a str>,
		revoked: impl IntoIterator<Item = &'a str>,
		deleted: impl IntoIterator<Item = &'a str>,
	) -> Self {
		let collect = |types: &mut dyn Iterator<Item = &'a str>| -> HashSet<String> {
			types.map(str::to_owned).collect()
		};
		Self {
			suspended: collect(&mut suspended.into_iter()),
			reactivated: collect(&mut reactivated.into_iter()),
			revoked: collect(&mut revoked.into_iter()),
			deleted: collect(&mut deleted.into_iter()),
		}
	}

	/// El aviso que significa `event_type`, si está aprobado.
	pub fn notice_for(&self, event_type: &str) -> Option<LifecycleNotice> {
		[
			(&self.suspended, LifecycleNotice::Suspended),
			(&self.reactivated, LifecycleNotice::Reactivated),
			(&self.revoked, LifecycleNotice::Revoked),
			(&self.deleted, LifecycleNotice::Deleted),
		]
		.into_iter()
		.find(|(types, _)| types.contains(event_type))
		.map(|(_, notice)| notice)
	}

	/// Todos los tipos aprobados, ordenados (para registrarlos en el outbox
	/// de `client-registry`).
	pub fn sorted(&self) -> Vec<&str> {
		let mut all: Vec<&str> = [
			&self.suspended,
			&self.reactivated,
			&self.revoked,
			&self.deleted,
		]
		.into_iter()
		.flatten()
		.map(String::as_str)
		.collect();
		all.sort_unstable();
		all.dedup();
		all
	}
}

/// Qué hizo el suscriptor con un aviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleOutcome {
	/// Cambió o eliminó un stream.
	Applied,
	/// Se confirma sin cambiar nada: aviso ya aplicado (FR-067), cliente sin
	/// stream o stream ya en ese estado.
	Unchanged,
	/// Tipo fuera de la lista aprobada.
	NotApproved,
}

pub struct ClientLifecycleSubscriber {
	types: ClientLifecycleTypes,
	uow: Arc<dyn UnitOfWork>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

const NAME: &str = "audit-and-security.client-lifecycle";

impl ClientLifecycleSubscriber {
	pub fn new(
		types: ClientLifecycleTypes,
		uow: Arc<dyn UnitOfWork>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			types,
			uow,
			audit,
			clock,
		}
	}

	pub fn approved_types(&self) -> &ClientLifecycleTypes {
		&self.types
	}

	/// Aplica un aviso. Una falla de almacenamiento es transitoria (se
	/// reintenta); una carga sin `client_id` válido es permanente.
	pub async fn apply(
		&self,
		message: &OutboxMessage,
	) -> Result<LifecycleOutcome, SubscriberError> {
		let Some(notice) = self.types.notice_for(&message.event_type) else {
			return Ok(LifecycleOutcome::NotApproved);
		};
		let client_id = client_id_of(&message.payload).ok_or_else(|| {
			// Ni el valor ni la carga van al motivo.
			SubscriberError::Permanent("aviso sin client_id válido".to_owned())
		})?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await.map_err(transient)?;
		let first_time = tx
			.processed_events()
			.mark(NAME, &message.event_id, now)
			.await
			.map_err(transient)?;
		if !first_time {
			// FR-067: ya aplicado; se confirma sin repetir efectos.
			return Ok(LifecycleOutcome::Unchanged);
		}
		let audit_kind = match notice {
			LifecycleNotice::Suspended | LifecycleNotice::Reactivated => {
				let Some(mut stream) = tx
					.streams()
					.lock_by_client(&client_id)
					.await
					.map_err(transient)?
				else {
					tx.commit().await.map_err(transient)?;
					return Ok(LifecycleOutcome::Unchanged);
				};
				let changed = if notice == LifecycleNotice::Suspended {
					stream.suspend(now)
				} else {
					stream.resume(now)
				};
				if changed {
					tx.streams().save(&stream).await.map_err(transient)?;
				}
				changed.then(|| kind_for_status(stream.status()))
			}
			LifecycleNotice::Revoked | LifecycleNotice::Deleted => {
				let existed = tx.streams().delete(&client_id).await.map_err(transient)?;
				if existed {
					tx.pending_sets()
						.discard_for_client(&client_id)
						.await
						.map_err(transient)?;
				}
				existed.then_some(StreamAuditKind::Deleted)
			}
		};
		tx.commit().await.map_err(transient)?;
		let Some(kind) = audit_kind else {
			return Ok(LifecycleOutcome::Unchanged);
		};
		emit(
			self.audit.as_ref(),
			kind,
			AuditActor::Context(NOTICE_CONTEXT),
			&client_id,
			now,
		)
		.await;
		Ok(LifecycleOutcome::Applied)
	}
}

fn client_id_of(payload: &Value) -> Option<ClientId> {
	match payload.get("client_id") {
		Some(Value::String(raw)) => ClientId::parse(raw).ok(),
		_ => None,
	}
}

fn transient(error: DomainError) -> SubscriberError {
	// El texto del error de almacenamiento ya es genérico (sin valores).
	SubscriberError::Transient(error.to_string())
}

#[async_trait]
impl OutboxSubscriber for ClientLifecycleSubscriber {
	fn name(&self) -> &str {
		NAME
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		self.apply(message).await.map(|_| ())
	}
}

impl fmt::Debug for ClientLifecycleSubscriber {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("ClientLifecycleSubscriber")
			.field("name", &NAME)
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::audit_and_security::application::ports::{StreamAuditKind, StreamQueries};
	use crate::audit_and_security::domain::{Delivery, RequestedEvents, Stream, StreamStatus};
	use crate::audit_and_security::infrastructure::memory::{
		InMemoryStore, ManualClock, RecordingAuditTrail,
	};
	use crate::outbox::{
		EventId, MemoryOutbox, NewOutboxMessage, OutboxRelay, OutboxStore, SubscriberRegistry,
	};
	use crate::shared_kernel::Timestamp;

	const T0: i64 = 1_800_000_000;

	// Tipos sintéticos de prueba: NO son nombres de producción.
	const SUSPENDED: &str = "test.client.suspended";
	const REACTIVATED: &str = "test.client.reactivated";
	const REVOKED: &str = "test.client.revoked";
	const DELETED: &str = "test.client.deleted";

	struct Fixture {
		store: InMemoryStore,
		audit: Arc<RecordingAuditTrail>,
		subscriber: ClientLifecycleSubscriber,
	}

	fn fixture() -> Fixture {
		let store = InMemoryStore::new();
		let audit = Arc::new(RecordingAuditTrail::new());
		let subscriber = ClientLifecycleSubscriber::new(
			ClientLifecycleTypes::new([SUSPENDED], [REACTIVATED], [REVOKED], [DELETED]),
			Arc::new(store.clone()),
			audit.clone(),
			Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0))),
		);
		Fixture {
			store,
			audit,
			subscriber,
		}
	}

	fn client() -> ClientId {
		ClientId::parse("app-fletes").unwrap()
	}

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + offset)
	}

	async fn put_stream(f: &Fixture, status: StreamStatus) {
		let mut stream = Stream::create(
			client(),
			Delivery::new(
				crate::audit_and_security::domain::DeliveryMethod::Poll,
				None,
			)
			.unwrap(),
			RequestedEvents::parse(["session-revoked"]).unwrap(),
			at(-100),
		);
		if status != StreamStatus::Enabled {
			stream.request_status(status, at(-50)).unwrap();
		}
		let mut tx = f.store_begin().await;
		assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
		tx.commit().await.unwrap();
	}

	async fn current(f: &Fixture) -> Option<Stream> {
		f.store.find(&client()).await.unwrap()
	}

	fn notice(event_type: &str, payload: serde_json::Value) -> OutboxMessage {
		OutboxMessage::from_new(
			1,
			EventId::generate().unwrap(),
			NewOutboxMessage {
				schema_version: 1,
				event_type: event_type.to_owned(),
				aggregate_type: "client".to_owned(),
				aggregate_id: "app-fletes".to_owned(),
				payload,
				occurred_at: at(-1),
			},
		)
	}

	fn for_client(event_type: &str) -> OutboxMessage {
		notice(event_type, json!({"client_id": "app-fletes"}))
	}

	// FR-063, FR-072: suspendido pausa, recuerda el estado y audita
	#[tokio::test]
	async fn fr063_a_suspension_pauses_the_stream_and_audits_it() {
		let f = fixture();
		put_stream(&f, StreamStatus::Enabled).await;
		assert_eq!(
			f.subscriber.apply(&for_client(SUSPENDED)).await,
			Ok(LifecycleOutcome::Applied)
		);
		let stream = current(&f).await.unwrap();
		assert_eq!(stream.status(), StreamStatus::Paused);
		assert_eq!(stream.suspended_from(), Some(StreamStatus::Enabled));
		// FR-064: pausado, no entrega
		assert!(!stream.delivers());
		let events = f.audit.events();
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].kind, StreamAuditKind::Paused);
		assert_eq!(events[0].actor, AuditActor::Context("client-registry"));
		assert_eq!(events[0].client_id, client());
		assert_eq!(events[0].at, at(0));
	}

	// FR-065, FR-072: la reactivación devuelve el estado previo, también
	// `paused` y `disabled`
	#[tokio::test]
	async fn fr065_a_reactivation_restores_the_state_before_the_suspension() {
		for previous in [
			StreamStatus::Enabled,
			StreamStatus::Paused,
			StreamStatus::Disabled,
		] {
			let f = fixture();
			put_stream(&f, previous).await;
			f.subscriber.apply(&for_client(SUSPENDED)).await.unwrap();
			f.subscriber.apply(&for_client(REACTIVATED)).await.unwrap();
			let stream = current(&f).await.unwrap();
			assert_eq!(stream.status(), previous, "{previous:?}");
			assert_eq!(stream.suspended_from(), None);
		}
	}

	// FR-066, FR-073: revocado o eliminado elimina el stream
	#[tokio::test]
	async fn fr066_fr073_a_revocation_or_deletion_removes_the_stream() {
		for kind in [REVOKED, DELETED] {
			let f = fixture();
			put_stream(&f, StreamStatus::Enabled).await;
			assert_eq!(
				f.subscriber.apply(&for_client(kind)).await,
				Ok(LifecycleOutcome::Applied)
			);
			assert!(current(&f).await.is_none(), "{kind}");
			assert_eq!(f.audit.events()[0].kind, StreamAuditKind::Deleted);
		}
	}

	// FR-067: el mismo aviso repetido (mismo id) y un aviso equivalente con
	// otro id se confirman sin aplicarse de nuevo
	#[tokio::test]
	async fn fr067_a_repeated_notice_is_confirmed_without_applying_it_again() {
		let f = fixture();
		put_stream(&f, StreamStatus::Paused).await;
		let first = for_client(SUSPENDED);
		assert_eq!(
			f.subscriber.apply(&first).await,
			Ok(LifecycleOutcome::Applied)
		);
		assert_eq!(
			f.subscriber.apply(&first).await,
			Ok(LifecycleOutcome::Unchanged)
		);
		// otro aviso de suspensión (distinto id): no pisa el estado previo
		assert_eq!(
			f.subscriber.apply(&for_client(SUSPENDED)).await,
			Ok(LifecycleOutcome::Unchanged)
		);
		assert_eq!(
			current(&f).await.unwrap().suspended_from(),
			Some(StreamStatus::Paused)
		);
		assert_eq!(f.audit.events().len(), 1);
		// reactivar dos veces: la segunda no cambia nada
		let resume = for_client(REACTIVATED);
		f.subscriber.apply(&resume).await.unwrap();
		assert_eq!(
			f.subscriber.apply(&resume).await,
			Ok(LifecycleOutcome::Unchanged)
		);
		assert_eq!(f.audit.events().len(), 2);
	}

	// sin stream no hay nada que hacer, pero el aviso se confirma
	#[tokio::test]
	async fn a_client_without_a_stream_is_confirmed_without_effects() {
		let f = fixture();
		for kind in [SUSPENDED, REACTIVATED, REVOKED, DELETED] {
			assert_eq!(
				f.subscriber.apply(&for_client(kind)).await,
				Ok(LifecycleOutcome::Unchanged),
				"{kind}"
			);
		}
		assert!(f.audit.events().is_empty());
	}

	// otro cliente no se ve afectado
	#[tokio::test]
	async fn another_clients_stream_is_untouched() {
		let f = fixture();
		put_stream(&f, StreamStatus::Enabled).await;
		let other = notice(REVOKED, json!({"client_id": "app-rutas"}));
		f.subscriber.apply(&other).await.unwrap();
		assert!(current(&f).await.is_some());
	}

	#[tokio::test]
	async fn unapproved_types_are_ignored_and_the_default_approves_nothing() {
		let f = fixture();
		put_stream(&f, StreamStatus::Enabled).await;
		assert_eq!(
			f.subscriber.apply(&for_client("otro.tipo")).await,
			Ok(LifecycleOutcome::NotApproved)
		);
		assert_eq!(current(&f).await.unwrap().status(), StreamStatus::Enabled);
		let none = ClientLifecycleSubscriber::new(
			ClientLifecycleTypes::none(),
			Arc::new(f.store.clone()),
			f.audit.clone(),
			Arc::new(ManualClock::new(at(0))),
		);
		assert_eq!(
			none.apply(&for_client(SUSPENDED)).await,
			Ok(LifecycleOutcome::NotApproved)
		);
		assert!(none.approved_types().sorted().is_empty());
	}

	// una carga sin `client_id` válido es permanente y no revela el valor
	#[tokio::test]
	async fn a_payload_without_a_valid_client_id_is_a_permanent_error() {
		let f = fixture();
		for payload in [
			json!({}),
			json!({"client_id": null}),
			json!({"client_id": 5}),
			json!({"client_id": "con espacio secreto"}),
		] {
			let error = f
				.subscriber
				.apply(&notice(SUSPENDED, payload))
				.await
				.unwrap_err();
			let SubscriberError::Permanent(reason) = error else {
				panic!("debía ser permanente");
			};
			assert!(!reason.contains("secreto"), "{reason}");
		}
	}

	// ADR-004: un fallo al confirmar es transitorio y el reintento aplica
	#[tokio::test]
	async fn a_failed_commit_is_transient_and_the_retry_applies() {
		let f = fixture();
		put_stream(&f, StreamStatus::Enabled).await;
		let message = for_client(SUSPENDED);
		f.store.fail_next_commit();
		assert!(matches!(
			f.subscriber.apply(&message).await,
			Err(SubscriberError::Transient(_))
		));
		assert_eq!(current(&f).await.unwrap().status(), StreamStatus::Enabled);
		assert_eq!(
			f.subscriber.apply(&message).await,
			Ok(LifecycleOutcome::Applied)
		);
		assert_eq!(current(&f).await.unwrap().status(), StreamStatus::Paused);
	}

	// ADR-004: de extremo a extremo por el outbox y su relay
	#[tokio::test]
	async fn the_outbox_relay_delivers_a_notice_to_the_subscriber() {
		let f = fixture();
		put_stream(&f, StreamStatus::Enabled).await;
		let outbox = Arc::new(MemoryOutbox::new());
		let message = NewOutboxMessage {
			schema_version: 1,
			event_type: SUSPENDED.to_owned(),
			aggregate_type: "client".to_owned(),
			aggregate_id: "app-fletes".to_owned(),
			payload: json!({"client_id": "app-fletes"}),
			occurred_at: at(-1),
		};
		outbox
			.append(EventId::generate().unwrap(), message)
			.unwrap();
		let mut registry = SubscriberRegistry::new();
		let subscriber = Arc::new(ClientLifecycleSubscriber::new(
			f.subscriber.approved_types().clone(),
			Arc::new(f.store.clone()),
			f.audit.clone(),
			Arc::new(ManualClock::new(at(0))),
		));
		for kind in subscriber.approved_types().sorted() {
			registry = registry.subscribe(kind, subscriber.clone());
		}
		let store: Arc<dyn OutboxStore> = outbox.clone();
		let relay = OutboxRelay::new(store, registry, Arc::new(|| at(0)));
		relay.poll_once().await.unwrap();
		assert_eq!(current(&f).await.unwrap().status(), StreamStatus::Paused);
		assert_eq!(f.audit.events().len(), 1);
	}

	#[test]
	fn types_are_looked_up_by_notice_and_listed_sorted() {
		let types = ClientLifecycleTypes::new([SUSPENDED], [REACTIVATED], [REVOKED], [DELETED]);
		assert_eq!(
			types.notice_for(SUSPENDED),
			Some(LifecycleNotice::Suspended)
		);
		assert_eq!(
			types.notice_for(REACTIVATED),
			Some(LifecycleNotice::Reactivated)
		);
		assert_eq!(types.notice_for(REVOKED), Some(LifecycleNotice::Revoked));
		assert_eq!(types.notice_for(DELETED), Some(LifecycleNotice::Deleted));
		assert_eq!(types.notice_for("x"), None);
		assert_eq!(
			types.sorted(),
			vec![DELETED, REACTIVATED, REVOKED, SUSPENDED]
		);
	}

	impl Fixture {
		async fn store_begin(
			&self,
		) -> Box<dyn crate::audit_and_security::application::ports::Transaction + '_> {
			use crate::audit_and_security::application::ports::UnitOfWork;
			self.store.begin().await.unwrap()
		}
	}
}
