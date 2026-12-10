//! Puertos de escritura de los streams y de los SETs pendientes.

use async_trait::async_trait;

use super::{ClientId, Stream};
use crate::shared_kernel::DomainError;

/// Escritura de streams dentro de una transacción. Un stream por
/// `client_id` (BR-012).
#[async_trait]
pub trait StreamRepository: Send {
	/// Inserta el stream salvo que su cliente ya tenga uno. `true` si lo
	/// insertó; `false` si ya existía (FR-039), sin modificar nada.
	async fn insert_if_absent(&mut self, stream: &Stream) -> Result<bool, DomainError>;

	/// El stream del cliente, **bloqueado** hasta que termine la transacción
	/// (`FOR UPDATE`): quien lo cambie, suspenda o elimine a la vez espera.
	async fn lock_by_client(&mut self, client_id: &ClientId)
	-> Result<Option<Stream>, DomainError>;

	/// Guarda los cambios de un stream existente.
	async fn save(&mut self, stream: &Stream) -> Result<(), DomainError>;

	/// Elimina el stream del cliente. `true` si existía.
	async fn delete(&mut self, client_id: &ClientId) -> Result<bool, DomainError>;
}
