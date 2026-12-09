//! Puerto de escritura de la auditoría (vive en el dominio).

use super::AuditEvent;
use crate::shared_kernel::DomainError;
use async_trait::async_trait;

/// Registro de auditoría **append-only** (NFR-005).
///
/// El puerto solo permite añadir: no ofrece actualizar ni borrar, así que
/// los eventos se conservan indefinidamente. Las escrituras toman `&mut self`
/// porque la aplicación las invoca dentro de una transacción (`UnitOfWork`,
/// D-1): un fallo al confirmar no deja eventos (SPEC, sección 13).
#[async_trait]
pub trait AuditLog: Send + Sync {
	async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::audit::{AuditEventType, AuditSubject};
	use crate::client_registry::domain::client::Actor;
	use crate::client_registry::domain::client::test_support::{client_id, ts};

	#[derive(Default)]
	struct FakeLog {
		events: Vec<AuditEvent>,
	}

	#[async_trait]
	impl AuditLog for FakeLog {
		async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError> {
			self.events.push(event);
			Ok(())
		}
	}

	fn event(secs: i64) -> AuditEvent {
		AuditEvent::new(
			AuditEventType::ClientSuspended,
			ts(secs),
			Actor::Administrator,
			AuditSubject::Client(client_id()),
		)
	}

	fn assert_object_safe_and_thread_safe(_: &dyn AuditLog) {}

	// NFR-005: el puerto solo añade; lo ya guardado no cambia ni se borra
	#[tokio::test]
	async fn nfr005_appending_keeps_every_previous_event_in_order() {
		let mut log = FakeLog::default();
		assert_object_safe_and_thread_safe(&log);
		let boxed: &mut dyn AuditLog = &mut log;
		boxed.append(event(1)).await.unwrap();
		boxed.append(event(2)).await.unwrap();
		boxed.append(event(3)).await.unwrap();
		assert_eq!(log.events, vec![event(1), event(2), event(3)]);
	}
}
