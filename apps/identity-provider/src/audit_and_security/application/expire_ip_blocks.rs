//! Cierre periódico de los bloqueos de IP expirados (FR-024, FR-068, BR-019).
//!
//! Los bloqueos ya dejan de aplicarse solos al pasar su hora (la vigencia se
//! calcula con el reloj, FR-024); este caso de uso registra su **fin por
//! expiración** y deja el evento de auditoría «bloqueo expirado» en la misma
//! transacción. Corre bajo el mismo candado por IP que el bloqueo y el
//! desbloqueo del administrador: **el primero que termina el bloqueo gana**
//! (SPEC, sección 13) y los demás no registran nada.

use std::sync::Arc;

use super::audit_facts::ip_block_expired;
use super::ports::{Clock, IpBlockQueries, UnitOfWork};
use crate::audit_and_security::domain::ClientIp;
use crate::shared_kernel::{DomainError, Timestamp};

pub struct ExpireIpBlocks {
	queries: Arc<dyn IpBlockQueries>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl ExpireIpBlocks {
	pub fn new(
		queries: Arc<dyn IpBlockQueries>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			queries,
			uow,
			clock,
		}
	}

	/// Una pasada: cierra hasta `limit` bloqueos expirados y devuelve
	/// cuántos cerró esta ejecución. Un fallo al cerrar una IP no detiene a
	/// las demás (se reintenta en la siguiente pasada); solo el fallo de
	/// listarlas se propaga.
	pub async fn run_once(&self, limit: u32) -> Result<u32, DomainError> {
		let now = self.clock.now();
		let mut closed = 0;
		for ip in self.queries.open_expired(now, limit).await? {
			match self.close(&ip, now).await {
				Ok(true) => closed += 1,
				Ok(false) => {}
				Err(_) => eprintln!(
					"audit-and-security: no se pudo cerrar un bloqueo de IP expirado; se reintenta"
				),
			}
		}
		Ok(closed)
	}

	/// Cierra el bloqueo abierto de `ip` si sigue abierto y expirado. `false`
	/// si otro ya lo terminó (o ya se reinició y vuelve a estar vigente).
	async fn close(&self, ip: &ClientIp, now: Timestamp) -> Result<bool, DomainError> {
		let mut tx = self.uow.begin().await?;
		let Some(mut block) = tx.ip_blocks().lock_open(ip).await? else {
			return Ok(false);
		};
		if !block.settle(now) {
			return Ok(false);
		}
		tx.ip_blocks().save(&block).await?;
		let event = ip_block_expired(block.ip(), block.expires_at())?;
		tx.audit_events().append(&event).await?;
		tx.commit().await?;
		Ok(true)
	}
}
