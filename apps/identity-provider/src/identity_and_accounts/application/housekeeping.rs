//! Limpieza periódica de lo que ya no cuenta (T-02, duda 5): intentos de
//! autorregistro vencidos, envíos de código fuera de su ventana y
//! verificaciones de correo cuyo código y cookie ya caducaron.
//!
//! No borra cuentas ni auditoría (la auditoría es permanente, NFR-013).

use std::sync::Arc;

use super::ports::{Clock, HousekeepingStore, PurgeReport};
use crate::identity_and_accounts::domain::{IP_WINDOW_SECS, SEND_WINDOW_SECS};
use crate::shared_kernel::DomainError;

/// Vigencia de la cookie de registro (24 h): pasada, el token del navegador
/// ya no llega y la verificación no se puede completar ni reenviar.
pub const VERIFICATION_RETENTION_SECS: i64 = 24 * 3_600;

#[derive(Clone)]
pub struct PurgeExpired {
	clock: Arc<dyn Clock>,
	store: Arc<dyn HousekeepingStore>,
}

impl PurgeExpired {
	pub fn new(clock: Arc<dyn Clock>, store: Arc<dyn HousekeepingStore>) -> Self {
		Self { clock, store }
	}

	/// Una pasada. Nunca toca lo que todavía cuenta para un límite:
	/// intentos dentro de la hora, envíos dentro de los 15 minutos y
	/// verificaciones dentro de las 24 horas desde su emisión.
	pub async fn run_once(&self) -> Result<PurgeReport, DomainError> {
		let now = self.clock.now();
		self.store
			.purge(
				now.plus_secs(-IP_WINDOW_SECS),
				now.plus_secs(-SEND_WINDOW_SECS),
				now.plus_secs(-VERIFICATION_RETENTION_SECS),
			)
			.await
	}
}
