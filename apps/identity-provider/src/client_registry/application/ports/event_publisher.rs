//! Publicación de eventos de dominio tras confirmar la transacción.

use crate::client_registry::domain::{AuditEvent, ClientEvent, InitialAccessTokenEvent};

/// Cualquier evento de dominio del registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainEvent {
	Client(ClientEvent),
	InitialAccessToken(InitialAccessTokenEvent),
}

impl DomainEvent {
	/// El evento de auditoría que corresponde a este hecho (FR-087, FR-088).
	pub fn audit_event(&self) -> AuditEvent {
		match self {
			Self::Client(event) => AuditEvent::from(event),
			Self::InitialAccessToken(event) => AuditEvent::from(event),
		}
	}
}

impl From<ClientEvent> for DomainEvent {
	fn from(event: ClientEvent) -> Self {
		Self::Client(event)
	}
}

impl From<InitialAccessTokenEvent> for DomainEvent {
	fn from(event: InitialAccessTokenEvent) -> Self {
		Self::InitialAccessToken(event)
	}
}

/// Publica los eventos **después** de confirmar la transacción. No devuelve
/// error: la operación ya está confirmada y no puede deshacerse; el adaptador
/// decide cómo registrar un fallo de entrega (nunca con secretos, NFR-003).
pub trait EventPublisher: Send + Sync {
	fn publish(&self, events: &[DomainEvent]);
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{client_id, ts};
	use crate::client_registry::domain::{
		Actor, AuditEventType, AuditSubject, InitialAccessTokenId,
	};

	// FR-087 / FR-088: un evento publicado se proyecta a su evento de auditoría
	#[test]
	fn a_domain_event_projects_to_its_audit_event() {
		let client = DomainEvent::from(ClientEvent::Suspended {
			client_id: client_id(),
			occurred_at: ts(5),
			actor: Actor::Administrator,
		});
		let audit = client.audit_event();
		assert_eq!(audit.event_type(), AuditEventType::ClientSuspended);
		assert_eq!(audit.subject(), &AuditSubject::Client(client_id()));

		let id = InitialAccessTokenId::parse("iat-0042").unwrap();
		let token = DomainEvent::from(InitialAccessTokenEvent::Used {
			token_id: id.clone(),
			occurred_at: ts(6),
			actor: Actor::Integrator,
		});
		let audit = token.audit_event();
		assert_eq!(audit.event_type(), AuditEventType::InitialAccessTokenUsed);
		assert_eq!(audit.subject(), &AuditSubject::InitialAccessToken(id));
	}

	struct Recorder(std::sync::Mutex<Vec<DomainEvent>>);

	impl EventPublisher for Recorder {
		fn publish(&self, events: &[DomainEvent]) {
			if let Ok(mut all) = self.0.lock() {
				all.extend_from_slice(events);
			}
		}
	}

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>(_: &T) {}
		let recorder = Recorder(std::sync::Mutex::new(Vec::new()));
		let publisher: &dyn EventPublisher = &recorder;
		assert_send_sync(publisher);
		publisher.publish(&[DomainEvent::from(ClientEvent::Demoted {
			client_id: client_id(),
			occurred_at: ts(1),
			actor: Actor::Administrator,
		})]);
		assert_eq!(recorder.0.lock().unwrap().len(), 1);
	}
}
