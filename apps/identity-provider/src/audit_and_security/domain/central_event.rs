//! Evento de la copia central (FR-001, FR-004, BR-002).

use serde_json::Value;

use super::{ClientId, ClientIp, EventType, OriginContext, Subject};
use crate::outbox::EventId;
use crate::shared_kernel::Timestamp;

/// Retención de la copia central: 90 días desde que el evento se guarda
/// (FR-005, BR-028), en segundos.
pub const RETENTION_SECS: i64 = 90 * 86_400;

/// Datos que aporta el origen para crear la copia de un evento.
#[derive(Debug, Clone, PartialEq)]
pub struct NewCentralEvent {
	pub source_event_id: EventId,
	pub origin: OriginContext,
	pub event_type: EventType,
	pub subject: Option<Subject>,
	pub client_id: Option<ClientId>,
	pub ip: Option<ClientIp>,
	pub occurred_at: Timestamp,
	/// Carga completa del evento de origen, opaca para este contexto
	/// (decisión 5).
	pub payload: Value,
}

/// Estado persistido de un evento, para rehidratarlo.
#[derive(Debug, Clone, PartialEq)]
pub struct CentralEventSnapshot {
	pub source_event_id: EventId,
	pub origin: OriginContext,
	pub event_type: EventType,
	pub subject: Option<Subject>,
	pub client_id: Option<ClientId>,
	pub ip: Option<ClientIp>,
	pub occurred_at: Timestamp,
	pub stored_at: Timestamp,
	pub payload: Value,
}

/// Copia inmutable de un evento de seguridad: solo se crea y se lee; no hay
/// operaciones que cambien sus campos (FR-004). Se elimina únicamente por
/// retención (FR-005).
#[derive(Debug, Clone, PartialEq)]
pub struct CentralEvent {
	source_event_id: EventId,
	origin: OriginContext,
	event_type: EventType,
	subject: Option<Subject>,
	client_id: Option<ClientId>,
	ip: Option<ClientIp>,
	occurred_at: Timestamp,
	stored_at: Timestamp,
	payload: Value,
}

impl CentralEvent {
	/// Alta de negocio: la copia nace con el instante en que se guarda
	/// (`stored_at`, de donde cuentan los 90 días).
	pub fn register(new: NewCentralEvent, stored_at: Timestamp) -> Self {
		Self {
			source_event_id: new.source_event_id,
			origin: new.origin,
			event_type: new.event_type,
			subject: new.subject,
			client_id: new.client_id,
			ip: new.ip,
			occurred_at: new.occurred_at,
			stored_at,
			payload: new.payload,
		}
	}

	/// Rehidratación desde la persistencia: no revalida políticas vigentes.
	pub fn restore(snapshot: CentralEventSnapshot) -> Self {
		Self {
			source_event_id: snapshot.source_event_id,
			origin: snapshot.origin,
			event_type: snapshot.event_type,
			subject: snapshot.subject,
			client_id: snapshot.client_id,
			ip: snapshot.ip,
			occurred_at: snapshot.occurred_at,
			stored_at: snapshot.stored_at,
			payload: snapshot.payload,
		}
	}

	pub fn source_event_id(&self) -> &EventId {
		&self.source_event_id
	}

	pub fn origin(&self) -> OriginContext {
		self.origin
	}

	pub fn event_type(&self) -> &EventType {
		&self.event_type
	}

	pub fn subject(&self) -> Option<&Subject> {
		self.subject.as_ref()
	}

	pub fn client_id(&self) -> Option<&ClientId> {
		self.client_id.as_ref()
	}

	pub fn ip(&self) -> Option<&ClientIp> {
		self.ip.as_ref()
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	pub fn stored_at(&self) -> Timestamp {
		self.stored_at
	}

	pub fn payload(&self) -> &Value {
		&self.payload
	}

	/// ¿Cumple la retención de 90 días en `now` (FR-005)? Un evento guardado
	/// hace exactamente 90 días ya expiró; uno de 89 sigue.
	pub fn is_expired_at(&self, now: Timestamp) -> bool {
		!self.stored_at.plus_secs(RETENTION_SECS).is_after(now)
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn new_event() -> NewCentralEvent {
		NewCentralEvent {
			source_event_id: EventId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
			origin: OriginContext::KeyManagement,
			event_type: EventType::parse("key_revoked").unwrap(),
			subject: None,
			client_id: None,
			ip: None,
			occurred_at: Timestamp::from_epoch_secs(100),
			payload: json!({"kid": "k"}),
		}
	}

	// FR-001: la copia conserva los campos del origen y añade `stored_at`
	#[test]
	fn register_keeps_the_origin_fields_and_stamps_the_storage_instant() {
		let event = CentralEvent::register(new_event(), Timestamp::from_epoch_secs(150));
		assert_eq!(event.origin(), OriginContext::KeyManagement);
		assert_eq!(event.event_type().as_str(), "key_revoked");
		assert_eq!(event.occurred_at(), Timestamp::from_epoch_secs(100));
		assert_eq!(event.stored_at(), Timestamp::from_epoch_secs(150));
		assert_eq!(event.payload(), &json!({"kid": "k"}));
		assert!(event.subject().is_none() && event.client_id().is_none() && event.ip().is_none());
	}

	// Creación y rehidratación producen el mismo valor
	#[test]
	fn restore_rebuilds_what_register_created() {
		let created = CentralEvent::register(new_event(), Timestamp::from_epoch_secs(150));
		let restored = CentralEvent::restore(CentralEventSnapshot {
			source_event_id: created.source_event_id().clone(),
			origin: created.origin(),
			event_type: created.event_type().clone(),
			subject: None,
			client_id: None,
			ip: None,
			occurred_at: created.occurred_at(),
			stored_at: created.stored_at(),
			payload: created.payload().clone(),
		});
		assert_eq!(restored, created);
	}

	// FR-005 / BR-028: los 90 días cuentan desde `stored_at`
	#[test]
	fn retention_is_90_days_from_the_storage_instant() {
		let stored = Timestamp::from_epoch_secs(1_000_000);
		let event = CentralEvent::register(new_event(), stored);
		assert!(!event.is_expired_at(stored.plus_secs(89 * 86_400)));
		assert!(!event.is_expired_at(stored.plus_secs(90 * 86_400 - 1)));
		assert!(event.is_expired_at(stored.plus_secs(90 * 86_400)));
	}
}
