//! Puerto de la limpieza periódica de contadores y verificaciones vencidos.

use async_trait::async_trait;

use crate::identity_and_accounts::domain::AccountId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Cuántas filas borró cada barrido.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeReport {
	pub registration_attempts: u64,
	pub verification_sends: u64,
	pub verifications: u64,
	pub email_changes: u64,
}

impl PurgeReport {
	pub fn total(&self) -> u64 {
		self.registration_attempts
			+ self.verification_sends
			+ self.verifications
			+ self.email_changes
	}
}

/// Una sola sentencia por tabla, sin transacción de negocio ni candados.
/// `purge` nunca toca cuentas ni auditoría (la auditoría es permanente).
#[async_trait]
pub trait HousekeepingStore: Send + Sync {
	/// Borra los intentos de autorregistro anteriores a `attempts_before`,
	/// los envíos de código anteriores a `sends_before` y las verificaciones
	/// (código y token del navegador) y los cambios de correo sin confirmar
	/// emitidos antes de `verifications_before`.
	async fn purge(
		&self,
		attempts_before: Timestamp,
		sends_before: Timestamp,
		verifications_before: Timestamp,
	) -> Result<PurgeReport, DomainError>;

	/// Hasta `limit` cuentas `en borrado` cuya gracia terminó en `now` o
	/// antes, la más antigua primero. Solo lectura: quien las elimina las
	/// vuelve a mirar en su transacción.
	async fn due_deletions(
		&self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<AccountId>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn HousekeepingStore>();
	}

	#[test]
	fn the_total_adds_every_table() {
		let report = PurgeReport {
			registration_attempts: 1,
			verification_sends: 2,
			verifications: 3,
			email_changes: 4,
		};
		assert_eq!(report.total(), 10);
	}
}
