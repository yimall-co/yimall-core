//! Evento de auditoría de una clave (FR-035, FR-037).

use super::AuditEventType;
use crate::key_management::domain::{Actor, Algorithm, KeyEvent, Kid};
use crate::shared_kernel::Timestamp;

/// Registro inmutable de un cambio del ciclo de vida: tipo, `kid`, `alg`,
/// fecha y actor. Sin campos de material privado: no tiene dónde ponerlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
	event_type: AuditEventType,
	kid: Kid,
	algorithm: Algorithm,
	occurred_at: Timestamp,
	actor: Actor,
}

impl AuditEvent {
	pub fn new(
		event_type: AuditEventType,
		kid: Kid,
		algorithm: Algorithm,
		occurred_at: Timestamp,
		actor: Actor,
	) -> Self {
		Self {
			event_type,
			kid,
			algorithm,
			occurred_at,
			actor,
		}
	}

	pub fn event_type(&self) -> AuditEventType {
		self.event_type
	}

	pub fn kid(&self) -> &Kid {
		&self.kid
	}

	pub fn algorithm(&self) -> Algorithm {
		self.algorithm
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	pub fn actor(&self) -> &Actor {
		&self.actor
	}
}

impl From<&KeyEvent> for AuditEvent {
	fn from(event: &KeyEvent) -> Self {
		Self::new(
			event.kind.into(),
			event.kid.clone(),
			event.algorithm,
			event.occurred_at,
			event.actor.clone(),
		)
	}
}
