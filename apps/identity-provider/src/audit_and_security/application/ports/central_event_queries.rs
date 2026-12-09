//! Puerto de consulta de la copia central (CQRS-lite: sin transacción ni
//! bloqueo de filas).

use async_trait::async_trait;

use crate::audit_and_security::domain::{
	CentralEvent, ClientId, EventType, OriginContext, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Tamaño de página de la consulta unificada (FR-006, BR-003).
pub const PAGE_SIZE: usize = 100;

/// Filtros combinables ya validados (FR-006): un evento los cumple si cumple
/// todos los enviados. Sin filtros, devuelve todo. El rango `desde`/`hasta`
/// incluye ambos extremos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventFilter {
	pub origin: Option<OriginContext>,
	pub subject: Option<Subject>,
	pub client_id: Option<ClientId>,
	pub event_type: Option<EventType>,
	pub from: Option<Timestamp>,
	pub to: Option<Timestamp>,
}

/// Una página de resultados: hasta [`PAGE_SIZE`] eventos, del más reciente al
/// más antiguo (a igual instante, el último en guardarse primero).
#[derive(Debug, Clone, PartialEq)]
pub struct EventPage {
	pub events: Vec<CentralEvent>,
	/// ¿Hay más eventos después de esta página?
	pub has_more: bool,
}

#[async_trait]
pub trait CentralEventQueries: Send + Sync {
	/// Página `page` (empieza en 1) de los eventos que cumplen `filter`.
	async fn search(&self, filter: &EventFilter, page: u32) -> Result<EventPage, DomainError>;
}
