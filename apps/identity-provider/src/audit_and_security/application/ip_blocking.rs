//! Bloqueo de una IP dentro de la transacción de la ingesta (FR-023, FR-082).

use super::audit_facts::{ip_block_expired, ip_blocked};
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
	if let Some(mut open) = tx.ip_blocks().lock_open(ip).await? {
		if open.is_active(now) {
			open.restart(now).map_err(internal)?;
			tx.ip_blocks().save(&open).await?;
			// FR-068: el reinicio de un bloqueo vigente también es «IP
			// bloqueada automáticamente» por la nueva alerta.
			return tx
				.audit_events()
				.append(&ip_blocked(ip, alert_id, now)?)
				.await;
		}
		// Un tramo vencido y sin cerrar termina aquí por expiración.
		if open.settle(now) {
			tx.ip_blocks().save(&open).await?;
			tx.audit_events()
				.append(&ip_block_expired(ip, open.expires_at())?)
				.await?;
		}
	}
	let id = IpBlockId::parse(EventId::generate()?.as_str()).map_err(internal)?;
	tx.ip_blocks()
		.save(&IpBlock::start(id, *ip, alert_id.clone(), now))
		.await?;
	tx.audit_events()
		.append(&ip_blocked(ip, alert_id, now)?)
		.await
}
