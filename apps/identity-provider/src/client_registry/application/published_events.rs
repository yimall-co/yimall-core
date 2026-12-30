//! Eventos de auditoría que se publican además en el *outbox* (FR-102,
//! BR-023, ADR-004).
//!
//! La auditoría local sigue siendo la fuente de verdad: el evento del
//! *outbox* se inserta en la **misma transacción** que ella y que el cambio
//! del agregado.

use serde_json::{Value, json};

use crate::client_registry::domain::{AuditEvent, AuditEventType, AuditSubject, TrustLevel};
use crate::outbox::NewOutboxMessage;

/// Versión del contrato de los eventos publicados (ADR-004: dentro de una
/// versión solo se permiten cambios aditivos).
pub const CLIENT_EVENT_SCHEMA_VERSION: u16 = 1;
/// Tipo de agregado de los eventos; su identificador es el `client_id`.
pub const CLIENT_AGGREGATE_TYPE: &str = "client";

/// ¿Se publica este tipo de evento de auditoría (BR-023)?
pub fn is_published(event_type: AuditEventType) -> bool {
	matches!(
		event_type,
		AuditEventType::ClientSuspended
			| AuditEventType::ClientReactivated
			| AuditEventType::ClientRevoked
			| AuditEventType::ClientPromoted
			| AuditEventType::ClientDemoted
			| AuditEventType::ClientDeleted
			| AuditEventType::ClientSecretRotated
	)
}

/// El evento del *outbox* de un evento de auditoría, o `None` si no se
/// publica. Carga: tipo, `client_id`, instante (segundos Unix), actor
/// (FR-089) y, en los cambios de nivel, el nivel nuevo (FR-098); nunca un
/// secreto ni un token (NFR-003).
pub fn outbox_message(event: &AuditEvent) -> Option<NewOutboxMessage> {
	let AuditSubject::Client(client_id) = event.subject() else {
		return None;
	};
	if !is_published(event.event_type()) {
		return None;
	}
	let event_type = event.event_type().as_str();
	let actor = match event.actor_client_id() {
		Some(id) => json!({"kind": event.actor_kind(), "client_id": id.as_str()}),
		None => json!({"kind": event.actor_kind()}),
	};
	let mut payload = json!({
		"event_type": event_type,
		"client_id": client_id.as_str(),
		"occurred_at": event.occurred_at().epoch_secs(),
		"actor": actor,
	});
	if let Some(level) = new_trust_level(event.event_type()) {
		payload["trust_level"] = Value::from(level.as_str());
	}
	Some(NewOutboxMessage {
		schema_version: CLIENT_EVENT_SCHEMA_VERSION,
		event_type: event_type.to_owned(),
		aggregate_type: CLIENT_AGGREGATE_TYPE.to_owned(),
		aggregate_id: client_id.as_str().to_owned(),
		payload,
		occurred_at: event.occurred_at(),
	})
}

/// Nivel con el que queda el cliente tras una promoción o una degradación.
fn new_trust_level(event_type: AuditEventType) -> Option<TrustLevel> {
	match event_type {
		AuditEventType::ClientPromoted => Some(TrustLevel::FirstParty),
		AuditEventType::ClientDemoted => Some(TrustLevel::ThirdParty),
		_ => None,
	}
}
