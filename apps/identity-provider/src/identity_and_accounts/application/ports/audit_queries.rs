//! Puerto de consulta de la auditoría de cuentas (US-022, FR-080).

use async_trait::async_trait;

use crate::identity_and_accounts::domain::{AccountAuditEvent, AccountId, AuditKind, SourceIp};
use crate::shared_kernel::{DomainError, Timestamp};

/// Eventos por página (FR-080, BR-031).
pub const AUDIT_PAGE_SIZE: usize = 100;

/// Filtros combinables ya validados: un evento los cumple si cumple todos
/// los enviados. El rango incluye ambos extremos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditEventFilter {
	pub kind: Option<AuditKind>,
	pub subject: Option<AccountId>,
	pub ip: Option<SourceIp>,
	pub from: Option<Timestamp>,
	pub to: Option<Timestamp>,
}

/// Una página: hasta [`AUDIT_PAGE_SIZE`] eventos, del más reciente al más
/// antiguo (a igual instante, el último registrado primero).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEventPage {
	pub events: Vec<AccountAuditEvent>,
	pub has_more: bool,
}

/// Consulta de la auditoría (CQRS-lite: sin transacción ni bloqueo).
#[async_trait]
pub trait AccountAuditQueries: Send + Sync {
	/// Página `page` (empieza en 1) de los eventos que cumplen `filter`.
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AccountAuditQueries>();
	}
}
