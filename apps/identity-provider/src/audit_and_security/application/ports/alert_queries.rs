//! Puerto de consulta de alertas (CQRS-lite: sin transacción ni bloqueo).

use async_trait::async_trait;

use crate::audit_and_security::domain::{Alert, ClientId, ClientIp, DetectionType, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// Filtros combinables ya validados (FR-017): una alerta los cumple si
/// cumple todos los enviados. `ip`, `subject` y `client_id` comparan con el
/// sujeto de la alerta. El rango `from`/`to` incluye ambos extremos y se
/// aplica al instante de la alerta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlertFilter {
	pub detection: Option<DetectionType>,
	pub ip: Option<ClientIp>,
	pub subject: Option<Subject>,
	pub client_id: Option<ClientId>,
	pub from: Option<Timestamp>,
	pub to: Option<Timestamp>,
}

/// Una página de alertas: hasta [`PAGE_SIZE`](super::PAGE_SIZE), de la más
/// reciente a la más antigua (a igual instante, la última en crearse primero).
#[derive(Debug, Clone, PartialEq)]
pub struct AlertPage {
	pub alerts: Vec<Alert>,
	pub has_more: bool,
}

#[async_trait]
pub trait AlertQueries: Send + Sync {
	/// Página `page` (empieza en 1) de las alertas que cumplen `filter`.
	async fn search(&self, filter: &AlertFilter, page: u32) -> Result<AlertPage, DomainError>;
}
