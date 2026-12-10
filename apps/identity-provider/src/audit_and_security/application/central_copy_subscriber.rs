//! Suscriptor del outbox que ingiere los eventos de seguridad de un contexto
//! de origen en la copia central (US-001, FR-001 a FR-003, BR-001, BR-002).
//!
//! Se instancia **uno por contexto de origen** y se registra en el
//! [`SubscriberRegistry`](crate::outbox::SubscriberRegistry) del outbox de ese
//! contexto (decisión 9): el origen es dato de construcción, no se infiere del
//! mensaje. La entrega del outbox es al menos una vez, así que la ingesta es
//! idempotente por el identificador del evento de origen (FR-002): el registro
//! de idempotencia y la copia se guardan en la misma transacción (ADR-004).

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::evaluate_detections::EvaluateDetections;
use super::generate_signals::GenerateSignals;
use super::ports::{AlertSink, Clock, UnitOfWork};
use crate::audit_and_security::domain::{
	CentralEvent, ClientId, ClientIp, EventType, InvalidValue, NewCentralEvent, OriginContext,
	Subject,
};
use crate::outbox::{OutboxMessage, OutboxSubscriber, SubscriberError};
use crate::shared_kernel::DomainError;

/// Lista cerrada de tipos aprobados de un origen (BR-001, FR-003).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovedTypes(HashSet<String>);

impl ApprovedTypes {
	pub fn new<'a>(types: impl IntoIterator<Item = &'a str>) -> Self {
		Self(types.into_iter().map(str::to_owned).collect())
	}

	/// Los tipos documentados del origen (ver
	/// [`OriginContext::documented_event_types`]).
	pub fn documented(origin: OriginContext) -> Self {
		Self::new(origin.documented_event_types().iter().copied())
	}

	/// Esta lista más `extra` (los tipos que alimentan las detecciones: la
	/// copia debe guardarlos para que la ventana los cuente).
	pub fn with_extra<'a>(mut self, extra: impl IntoIterator<Item = &'a str>) -> Self {
		self.0.extend(extra.into_iter().map(str::to_owned));
		self
	}

	pub fn contains(&self, event_type: &str) -> bool {
		self.0.contains(event_type)
	}

	/// Tipos aprobados, ordenados (para registrarlos en el outbox).
	pub fn sorted(&self) -> Vec<&str> {
		let mut types: Vec<&str> = self.0.iter().map(String::as_str).collect();
		types.sort_unstable();
		types
	}
}

/// Qué hizo la ingesta con un evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestOutcome {
	/// Se guardó en la copia central.
	Stored,
	/// Ya estaba (FR-002): no se guardó de nuevo.
	Duplicate,
	/// Tipo fuera de la lista aprobada (FR-003): no se guardó.
	NotApproved,
}

/// Detección encadenada a la ingesta y destino de las alertas.
struct Detection {
	evaluator: Arc<EvaluateDetections>,
	sink: Arc<dyn AlertSink>,
}

pub struct CentralCopySubscriber {
	name: String,
	origin: OriginContext,
	approved: ApprovedTypes,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	detection: Option<Detection>,
	signals: Option<Arc<GenerateSignals>>,
}

impl CentralCopySubscriber {
	/// Suscriptor del contexto `origin` con sus tipos aprobados. El nombre
	/// (estable) identifica sus confirmaciones en el outbox del origen y su
	/// registro de idempotencia.
	pub fn new(
		origin: OriginContext,
		approved: ApprovedTypes,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			name: format!("audit-and-security.central-copy.{}", origin.as_str()),
			origin,
			approved,
			uow,
			clock,
			detection: None,
			signals: None,
		}
	}

	/// Encadena la generación de señales SSF a la ingesta: tras guardar un
	/// evento **nuevo** (y evaluar sus detecciones) genera, en la misma
	/// transacción, los SETs pendientes que origine (US-014 a US-018) y, ya
	/// confirmada, audita los descartados e intenta firmar. Sin esta llamada
	/// no se genera ninguna señal.
	pub fn with_signals(mut self, signals: Arc<GenerateSignals>) -> Self {
		self.signals = Some(signals);
		self
	}

	/// Encadena las detecciones a la ingesta: tras guardar un evento
	/// **nuevo** (los duplicados no llegan aquí, FR-015) las evalúa en la
	/// misma transacción y, ya confirmada, avisa a `sink` de cada alerta
	/// creada. Sin esta llamada, el suscriptor solo copia (T-01).
	pub fn with_detection(
		mut self,
		evaluator: Arc<EvaluateDetections>,
		sink: Arc<dyn AlertSink>,
	) -> Self {
		self.detection = Some(Detection { evaluator, sink });
		self
	}

	pub fn origin(&self) -> OriginContext {
		self.origin
	}

	pub fn approved_types(&self) -> &ApprovedTypes {
		&self.approved
	}

	/// Ingiere un evento. Una falla de almacenamiento es transitoria
	/// (se reintenta); un campo malformado es permanente (se aparta).
	pub async fn ingest(&self, message: &OutboxMessage) -> Result<IngestOutcome, SubscriberError> {
		if !self.approved.contains(&message.event_type) {
			return Ok(IngestOutcome::NotApproved);
		}
		let new = self.to_new_event(message).map_err(|invalid| {
			// Solo el nombre del campo: ni el valor ni la carga van al motivo.
			SubscriberError::Permanent(format!("evento no procesable: {invalid}"))
		})?;
		let now = self.clock.now();
		let event = CentralEvent::register(new, now);
		let mut tx = self.uow.begin().await.map_err(transient)?;
		let first_time = tx
			.processed_events()
			.mark(&self.name, &message.event_id, now)
			.await
			.map_err(transient)?;
		let mut raised = Vec::new();
		let mut batch = None;
		let outcome = if first_time {
			let inserted = tx
				.central_events()
				.insert_if_absent(&event)
				.await
				.map_err(transient)?;
			if inserted {
				if let Some(detection) = &self.detection {
					raised = detection
						.evaluator
						.evaluate(tx.as_mut(), &event, now)
						.await
						.map_err(transient)?;
				}
				if let Some(signals) = &self.signals {
					batch = Some(
						signals
							.generate(tx.as_mut(), &event, &raised, now)
							.await
							.map_err(transient)?,
					);
				}
				IngestOutcome::Stored
			} else {
				IngestOutcome::Duplicate
			}
		} else {
			IngestOutcome::Duplicate
		};
		tx.commit().await.map_err(transient)?;
		self.notify(&raised).await;
		if let (Some(signals), Some(batch)) = (&self.signals, &batch) {
			signals.finish(batch, now).await;
		}
		Ok(outcome)
	}

	/// Avisa al sumidero de cada alerta creada, ya confirmada. Un fallo del
	/// sumidero no deshace la alerta ni la ingesta: no hay reintento de la
	/// ingesta que lo repita (sería `Duplicate`), así que solo se registra,
	/// sin datos de la alerta.
	async fn notify(&self, raised: &[crate::audit_and_security::domain::Alert]) {
		let Some(detection) = &self.detection else {
			return;
		};
		for alert in raised {
			if detection.sink.alert_raised(alert).await.is_err() {
				eprintln!("audit-and-security: el destino de alertas no aceptó una alerta nueva");
			}
		}
	}

	/// Campos comunes del evento de origen: `sub`, `client_id` e `ip` son
	/// opcionales y se leen del primer nivel de la carga cuando el origen los
	/// publica (`key-management` no los tiene).
	fn to_new_event(&self, message: &OutboxMessage) -> Result<NewCentralEvent, InvalidValue> {
		Ok(NewCentralEvent {
			source_event_id: message.event_id.clone(),
			origin: self.origin,
			event_type: EventType::parse(&message.event_type)?,
			subject: optional_text(&message.payload, "sub")?
				.map(Subject::parse)
				.transpose()?,
			client_id: optional_text(&message.payload, "client_id")?
				.map(ClientId::parse)
				.transpose()?,
			ip: optional_text(&message.payload, "ip")?
				.map(ClientIp::parse)
				.transpose()?,
			occurred_at: message.occurred_at,
			payload: message.payload.clone(),
		})
	}
}

/// Campo de texto opcional de la carga: ausente o `null` es `None`; presente
/// con otro tipo es inválido.
fn optional_text<'a>(
	payload: &'a Value,
	key: &'static str,
) -> Result<Option<&'a str>, InvalidValue> {
	match payload.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(text)) => Ok(Some(text)),
		Some(_) => Err(InvalidValue::new(key)),
	}
}

fn transient(error: DomainError) -> SubscriberError {
	// El texto del error de almacenamiento ya es genérico (sin valores).
	SubscriberError::Transient(error.to_string())
}

#[async_trait]
impl OutboxSubscriber for CentralCopySubscriber {
	fn name(&self) -> &str {
		&self.name
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		self.ingest(message).await.map(|_| ())
	}
}

impl fmt::Debug for CentralCopySubscriber {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("CentralCopySubscriber")
			.field("name", &self.name)
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use serde_json::json;

	use super::*;
	use crate::audit_and_security::application::ports::{CentralEventQueries, EventFilter};
	use crate::audit_and_security::infrastructure::memory::{InMemoryStore, ManualClock};
	use crate::outbox::{
		EventId, MemoryOutbox, NewOutboxMessage, OutboxRelay, OutboxStore, SubscriberRegistry,
	};
	use crate::shared_kernel::Timestamp;

	const T0: i64 = 1_800_000_000;
	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";

	struct Fixture {
		store: InMemoryStore,
		clock: Arc<ManualClock>,
		subscriber: CentralCopySubscriber,
	}

	fn fixture() -> Fixture {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let subscriber = CentralCopySubscriber::new(
			OriginContext::KeyManagement,
			ApprovedTypes::documented(OriginContext::KeyManagement),
			Arc::new(store.clone()),
			clock.clone(),
		);
		Fixture {
			store,
			clock,
			subscriber,
		}
	}

	fn message(event_type: &str, payload: serde_json::Value) -> OutboxMessage {
		OutboxMessage::from_new(
			1,
			EventId::generate().unwrap(),
			NewOutboxMessage {
				schema_version: 1,
				event_type: event_type.to_owned(),
				aggregate_type: "key".to_owned(),
				aggregate_id: "kid".to_owned(),
				payload,
				occurred_at: Timestamp::from_epoch_secs(T0 - 10),
			},
		)
	}

	async fn all(store: &InMemoryStore) -> Vec<CentralEvent> {
		store
			.search(&EventFilter::default(), 1)
			.await
			.unwrap()
			.events
	}

	// FR-001: el evento aprobado se guarda con su contexto de origen y los
	// campos del origen
	#[tokio::test]
	async fn an_approved_event_is_stored_with_its_origin_context() {
		let f = fixture();
		let msg = message(
			"key_revoked",
			json!({"kid": "k1", "sub": SUB, "client_id": "app-fletes", "ip": "::ffff:203.0.113.7"}),
		);
		assert_eq!(f.subscriber.ingest(&msg).await, Ok(IngestOutcome::Stored));
		let events = all(&f.store).await;
		assert_eq!(events.len(), 1);
		let event = &events[0];
		assert_eq!(event.source_event_id(), &msg.event_id);
		assert_eq!(event.origin(), OriginContext::KeyManagement);
		assert_eq!(event.event_type().as_str(), "key_revoked");
		assert_eq!(event.subject().unwrap().as_str(), SUB);
		assert_eq!(event.client_id().unwrap().as_str(), "app-fletes");
		assert_eq!(event.ip().unwrap().to_string(), "203.0.113.7");
		assert_eq!(event.occurred_at(), msg.occurred_at);
		assert_eq!(event.stored_at(), Timestamp::from_epoch_secs(T0));
		assert_eq!(event.payload(), &msg.payload);
	}

	// los campos opcionales ausentes (key-management no los publica)
	#[tokio::test]
	async fn optional_fields_may_be_absent_or_null() {
		let f = fixture();
		f.subscriber
			.ingest(&message("rotation_failed", json!({"kid": "k"})))
			.await
			.unwrap();
		f.subscriber
			.ingest(&message("disabled_by_limit", json!({"sub": null})))
			.await
			.unwrap();
		for event in all(&f.store).await {
			assert!(event.subject().is_none());
			assert!(event.client_id().is_none() && event.ip().is_none());
		}
	}

	// FR-002: un evento recibido dos veces se guarda una sola vez
	#[tokio::test]
	async fn the_same_event_twice_is_stored_once() {
		let f = fixture();
		let msg = message("key_revoked", json!({}));
		assert_eq!(f.subscriber.ingest(&msg).await, Ok(IngestOutcome::Stored));
		f.clock.advance_secs(60);
		assert_eq!(
			f.subscriber.ingest(&msg).await,
			Ok(IngestOutcome::Duplicate)
		);
		let events = all(&f.store).await;
		assert_eq!(events.len(), 1);
		// FR-004: la segunda entrega no modificó la copia
		assert_eq!(events[0].stored_at(), Timestamp::from_epoch_secs(T0));
	}

	// FR-003: un tipo no aprobado no se copia
	#[tokio::test]
	async fn an_unapproved_type_is_not_stored() {
		let f = fixture();
		for kind in ["key_generated", "concesion_otorgada"] {
			assert_eq!(
				f.subscriber.ingest(&message(kind, json!({}))).await,
				Ok(IngestOutcome::NotApproved)
			);
		}
		assert!(f.store.is_empty());
	}

	// un campo malformado es un error permanente que no revela el valor
	#[tokio::test]
	async fn a_malformed_field_is_a_permanent_error_without_the_value() {
		let f = fixture();
		for payload in [
			json!({"sub": "no-es-uuid-pii"}),
			json!({"client_id": "con espacio"}),
			json!({"ip": "999.1.1.1"}),
			json!({"sub": 42}),
		] {
			let error = f
				.subscriber
				.ingest(&message("key_revoked", payload))
				.await
				.unwrap_err();
			let SubscriberError::Permanent(reason) = error else {
				panic!("debía ser permanente");
			};
			assert!(
				!reason.contains("pii") && !reason.contains("espacio"),
				"{reason}"
			);
		}
		assert!(f.store.is_empty());
	}

	// ADR-004: un fallo al confirmar es transitorio y no deja copia ni
	// registro de idempotencia: el reintento sí guarda
	#[tokio::test]
	async fn a_failed_commit_is_transient_and_the_retry_stores() {
		let f = fixture();
		let msg = message("key_revoked", json!({}));
		f.store.fail_next_commit();
		assert!(matches!(
			f.subscriber.ingest(&msg).await,
			Err(SubscriberError::Transient(_))
		));
		assert!(f.store.is_empty());
		assert_eq!(f.subscriber.ingest(&msg).await, Ok(IngestOutcome::Stored));
		assert_eq!(f.store.len(), 1);
	}

	// el nombre es estable y distinto por contexto de origen
	#[test]
	fn the_subscriber_name_is_stable_per_origin() {
		let f = fixture();
		assert_eq!(
			f.subscriber.name(),
			"audit-and-security.central-copy.key-management"
		);
	}

	// ADR-004 de extremo a extremo: el relay entrega desde un MemoryOutbox y
	// una redelivery (reinicio entre la entrega y la confirmación) no duplica
	#[tokio::test]
	async fn the_relay_delivers_from_a_memory_outbox_without_duplicates() {
		let f = fixture();
		let outbox = MemoryOutbox::new();
		let id = EventId::generate().unwrap();
		outbox
			.append(
				id.clone(),
				NewOutboxMessage {
					schema_version: 1,
					event_type: "key_revoked".to_owned(),
					aggregate_type: "key".to_owned(),
					aggregate_id: "kid-1".to_owned(),
					payload: json!({"kid": "kid-1"}),
					occurred_at: Timestamp::from_epoch_secs(T0),
				},
			)
			.unwrap();
		let subscriber = Arc::new(f.subscriber);
		let mut registry = SubscriberRegistry::new();
		for kind in subscriber.approved_types().sorted() {
			registry = registry.subscribe(kind, subscriber.clone());
		}
		let relay = OutboxRelay::new(
			Arc::new(outbox.clone()),
			registry,
			Arc::new(|| Timestamp::from_epoch_secs(T0)),
		);
		relay.poll_once().await.unwrap();
		assert!(outbox.pending().await.unwrap().is_empty());
		let events = all(&f.store).await;
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].source_event_id(), &id);

		// redelivery: la misma fila vuelve a llegar al suscriptor
		let replay = message("key_revoked", json!({"kid": "kid-1"}));
		let replay = OutboxMessage {
			event_id: id,
			..replay
		};
		assert_eq!(
			subscriber.ingest(&replay).await,
			Ok(IngestOutcome::Duplicate)
		);
		assert_eq!(f.store.len(), 1);
	}
}
