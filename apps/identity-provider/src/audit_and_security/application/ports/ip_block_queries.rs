//! Puertos de consulta de bloqueos de IP (CQRS-lite: sin transacción ni
//! bloqueo de filas).

use async_trait::async_trait;

use crate::audit_and_security::domain::{ClientIp, IpBlock};
use crate::shared_kernel::{DomainError, Timestamp};

/// Vigentes o históricos (FR-026): «vigente» es sin fin registrado y antes de
/// su expiración **en el instante de la consulta**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStateFilter {
	Active,
	Historical,
}

/// Filtros combinables ya validados (FR-026).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpBlockFilter {
	pub ip: Option<ClientIp>,
	pub state: Option<BlockStateFilter>,
}

/// Una página de bloqueos: hasta [`PAGE_SIZE`](super::PAGE_SIZE), del más
/// reciente al más antiguo por inicio (a igual inicio, el último en crearse
/// primero).
#[derive(Debug, Clone, PartialEq)]
pub struct IpBlockPage {
	pub blocks: Vec<IpBlock>,
	pub has_more: bool,
}

#[async_trait]
pub trait IpBlockQueries: Send + Sync {
	/// Página `page` (empieza en 1) de los bloqueos que cumplen `filter`,
	/// evaluando la vigencia en `now`.
	async fn search(
		&self,
		filter: &IpBlockFilter,
		page: u32,
		now: Timestamp,
	) -> Result<IpBlockPage, DomainError>;

	/// El bloqueo vigente de `ip` en `now`, si lo hay.
	async fn active_for(
		&self,
		ip: &ClientIp,
		now: Timestamp,
	) -> Result<Option<IpBlock>, DomainError>;

	/// IPs con un bloqueo abierto (sin fin registrado) cuya hora de
	/// expiración ya pasó en `now`, hasta `limit`, del más antiguo al más
	/// reciente. Alimenta el cierre periódico de bloqueos expirados (FR-024,
	/// FR-068).
	async fn open_expired(&self, now: Timestamp, limit: u32) -> Result<Vec<ClientIp>, DomainError>;
}
