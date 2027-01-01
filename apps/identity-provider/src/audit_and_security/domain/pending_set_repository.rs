//! Puertos de escritura de los SETs pendientes y de los `client_id`
//! guardados por cuenta.

use async_trait::async_trait;

use super::{ClientId, PendingSet, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// SETs pendientes de un stream, dentro de una transacción.
#[async_trait]
pub trait PendingSetRepository: Send {
	/// Guarda un SET recién generado. El `jti` es único.
	async fn insert(&mut self, set: &PendingSet) -> Result<(), DomainError>;

	/// Elimina los SETs del cliente al eliminarse su stream (FR-042, FR-066)
	/// y devuelve cuántos estaban pendientes de entrega.
	async fn discard_for_client(&mut self, client_id: &ClientId) -> Result<u64, DomainError>;
}

/// `client_id` guardados para el `sub` de una cuenta al desactivarse o pasar a
/// «en borrado» (FR-054, FR-080); destinatarios de `account-purged` (FR-055). Sin consultar a
/// `consent-and-grants`.
#[async_trait]
pub trait AccountClientRepository: Send {
	/// Añade `clients` a los ya guardados del `sub` (sin duplicar).
	async fn remember(
		&mut self,
		sub: &Subject,
		clients: &[ClientId],
		at: Timestamp,
	) -> Result<(), DomainError>;

	/// Los `client_id` guardados para el `sub`.
	async fn recall(&mut self, sub: &Subject) -> Result<Vec<ClientId>, DomainError>;

	/// Olvida los `client_id` del `sub` (ya se usaron para `account-purged`).
	async fn forget(&mut self, sub: &Subject) -> Result<(), DomainError>;
}
