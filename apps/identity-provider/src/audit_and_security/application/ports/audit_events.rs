//! Puertos de la auditoría propia: registro suelto y consulta (US-022).

use async_trait::async_trait;

use crate::audit_and_security::domain::{AuditEvent, AuditEventKind, ClientId, ClientIp};
use crate::shared_kernel::{DomainError, Timestamp};

/// Filtros combinables ya validados (FR-085): un evento los cumple si cumple
/// todos los enviados. `client_id` e `ip` comparan con los identificadores
/// del objeto. El rango `from`/`to` incluye ambos extremos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditEventFilter {
	pub kind: Option<AuditEventKind>,
	pub client_id: Option<ClientId>,
	pub ip: Option<ClientIp>,
	pub from: Option<Timestamp>,
	pub to: Option<Timestamp>,
}

/// Una página de eventos: hasta [`PAGE_SIZE`](super::PAGE_SIZE), del más
/// reciente al más antiguo (a igual instante, el último en registrarse
/// primero).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEventPage {
	pub events: Vec<AuditEvent>,
	pub has_more: bool,
}

/// Consulta de la auditoría propia (CQRS-lite: sin transacción ni bloqueo).
#[async_trait]
pub trait AuditEventQueries: Send + Sync {
	/// Página `page` (empieza en 1) de los eventos que cumplen `filter`.
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError>;
}

/// Registro de un evento **fuera** de una transacción de negocio: hechos que
/// ya ocurrieron (streams, SETs, envíos al webhook, consultas). Una sola
/// sentencia de inserción, sin lecturas ni bloqueos.
#[async_trait]
pub trait AuditEventLog: Send + Sync {
	async fn append(&self, event: &AuditEvent) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AuditEventQueries>();
		assert_send_sync::<dyn AuditEventLog>();
	}
}
