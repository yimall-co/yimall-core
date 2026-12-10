//! Lectura y actualización de los SETs pendientes fuera de la transacción de
//! la ingesta: la firma con reintentos (T-05) y la entrega push/poll (T-06).

use async_trait::async_trait;

use crate::audit_and_security::domain::{ClientId, Jti, PendingSet};
use crate::shared_kernel::{DomainError, Timestamp};

#[async_trait]
pub trait PendingSetStore: Send + Sync {
	/// Toma hasta `limit` SETs pendientes **sin firmar** cuyo siguiente
	/// intento de firma es debido en `now` (los más antiguos primero) y los
	/// **arrienda**: nadie más los toma hasta que venza el arrendamiento.
	async fn claim_unsigned_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError>;

	/// Guarda lo que cambia de un SET existente: JWS, intentos de firma,
	/// siguiente intento, intentos y siguiente entrega push, estado, instante
	/// de resolución y motivo del descarte. Es el punto de escritura de la
	/// entrega (entregado, descartado, reintentos).
	async fn save(&self, set: &PendingSet) -> Result<(), DomainError>;

	/// El SET con ese `jti`.
	async fn find(&self, jti: &Jti) -> Result<Option<PendingSet>, DomainError>;

	/// SETs **firmados y pendientes** de entrega del cliente, los más
	/// antiguos primero (para el poll).
	async fn deliverable_for_client(
		&self,
		client_id: &ClientId,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError>;

	/// Toma hasta `limit` SETs **firmados y pendientes** cuyo stream es
	/// `enabled` con entrega push y cuyo siguiente intento de entrega es
	/// debido en `now` (los más antiguos primero) y los **arrienda**: nadie
	/// más los toma hasta que venza el arrendamiento, así dos ejecutores no
	/// envían el mismo SET a la vez (FR-058, FR-059).
	async fn claim_push_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError>;

	/// SETs **firmados y pendientes** de streams con entrega poll generados
	/// en `generated_at <= generated_before`, los más antiguos primero
	/// (FR-062). No arrienda: descartar es idempotente.
	async fn poll_expired(
		&self,
		generated_before: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn PendingSetStore>();
	}
}
