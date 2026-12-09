//! Bloqueo de una IP dentro de la transacción de la ingesta (FR-023, FR-082).

use super::ports::Transaction;
use crate::audit_and_security::domain::{AlertId, ClientIp, IpBlock, IpBlockId};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Bloquea `ip` 1 hora por la alerta `alert_id`, o reinicia el bloqueo
/// vigente para que expire 1 hora después de esta alerta (FR-082, BR-024).
/// Un bloqueo abierto cuya hora ya pasó se cierra como expirado y arranca
/// otro: el historial conserva cada tramo.
///
/// Corre en la transacción de la alerta: o quedan alerta y bloqueo, o ninguno.
pub(super) async fn block_ip(
	tx: &mut dyn Transaction,
	ip: &ClientIp,
	alert_id: &AlertId,
	now: Timestamp,
) -> Result<(), DomainError> {
	let internal = |_| DomainError::unavailable("no se pudo bloquear la IP");
	let blocks = tx.ip_blocks();
	if let Some(mut open) = blocks.lock_open(ip).await? {
		if open.is_active(now) {
			open.restart(now).map_err(internal)?;
			return blocks.save(&open).await;
		}
		open.settle(now);
		blocks.save(&open).await?;
	}
	let id = IpBlockId::parse(EventId::generate()?.as_str()).map_err(internal)?;
	blocks
		.save(&IpBlock::start(id, *ip, alert_id.clone(), now))
		.await
}
