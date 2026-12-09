//! Puerto de escritura de la copia central.

use async_trait::async_trait;

use super::CentralEvent;
use crate::shared_kernel::{DomainError, Timestamp};

/// Escritura de la copia central dentro de una transacción. La copia es
/// inmutable: el puerto solo inserta y purga (FR-004, FR-005).
#[async_trait]
pub trait CentralEventRepository: Send {
	/// Guarda el evento salvo que su `source_event_id` ya esté (FR-002).
	/// `true` si lo insertó; `false` si ya existía (no modifica nada).
	async fn insert_if_absent(&mut self, event: &CentralEvent) -> Result<bool, DomainError>;

	/// Elimina los eventos guardados en `cutoff` o antes (retención de 90
	/// días, FR-005) y devuelve cuántos eliminó.
	async fn purge_stored_at_or_before(&mut self, cutoff: Timestamp) -> Result<u64, DomainError>;
}
