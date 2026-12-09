//! «¿IP bloqueada?» (US-008, FR-025).

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{BlockStatus, Clock, IpBlockQueries, IpBlockQuery};
use crate::audit_and_security::domain::ClientIp;
use crate::shared_kernel::DomainError;

/// Implementación en proceso del puerto [`IpBlockQuery`]: lee el estado
/// confirmado sin transacción ni bloqueo de filas.
pub struct CheckIpBlocked {
	queries: Arc<dyn IpBlockQueries>,
	clock: Arc<dyn Clock>,
}

impl CheckIpBlocked {
	pub fn new(queries: Arc<dyn IpBlockQueries>, clock: Arc<dyn Clock>) -> Self {
		Self { queries, clock }
	}
}

#[async_trait]
impl IpBlockQuery for CheckIpBlocked {
	async fn is_blocked(&self, ip: &ClientIp) -> Result<BlockStatus, DomainError> {
		let now = self.clock.now();
		Ok(match self.queries.active_for(ip, now).await? {
			Some(block) => BlockStatus::Blocked {
				// Un bloqueo vigente siempre tiene al menos 1 segundo.
				retry_after_secs: block.remaining_secs(now).unwrap_or(1),
			},
			None => BlockStatus::NotBlocked,
		})
	}
}
