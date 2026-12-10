//! Desbloqueo de una IP por el administrador (US-009, FR-027).

use std::sync::Arc;

use super::audit_admin_error::AuditAdminError;
use super::audit_facts::{ip_block_expired, ip_unblocked};
use super::central_event_filters::InvalidFilter;
use super::ports::{AdminAuthenticator, Clock, UnitOfWork};
use crate::audit_and_security::domain::ClientIp;

/// Termina el bloqueo vigente de una IP. Transaccional: toma el candado de
/// la IP, así que si el bloqueo expira o lo termina otro a la vez, **el
/// primero que lo termina gana** y el otro recibe `not_found` (SPEC,
/// sección 13).
pub struct UnblockIp {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl UnblockIp {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			uow,
			clock,
		}
	}

	/// La autenticación va primero (FR-008); una IP mal formada es
	/// `invalid_request`; sin bloqueo vigente, `NotFound` (FR-027).
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		raw_ip: &str,
	) -> Result<(), AuditAdminError> {
		let admin = self.authenticator.authenticate(authorization).await?;
		let ip = ClientIp::parse(raw_ip).map_err(|_| InvalidFilter { parameter: "ip" })?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let Some(mut block) = tx.ip_blocks().lock_open(&ip).await? else {
			return Err(AuditAdminError::NotFound);
		};
		if block.is_active(now) {
			block
				.unblock(now)
				.map_err(|_| AuditAdminError::Unavailable("bloqueo incoherente".into()))?;
			tx.ip_blocks().save(&block).await?;
			// FR-068: «IP desbloqueada por el administrador», en la misma
			// transacción que el desbloqueo.
			tx.audit_events()
				.append(&ip_unblocked(&ip, admin.id(), now)?)
				.await?;
			tx.commit().await?;
			Ok(())
		} else {
			// Vencido y sin cerrar: se cierra como expirado y no hay nada que
			// desbloquear.
			if block.settle(now) {
				tx.ip_blocks().save(&block).await?;
				tx.audit_events()
					.append(&ip_block_expired(&ip, block.expires_at())?)
					.await?;
				tx.commit().await?;
			}
			Err(AuditAdminError::NotFound)
		}
	}
}
