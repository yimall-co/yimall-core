//! Gancho de SETs pendientes: aún no hay tabla `pending_sets`.

use async_trait::async_trait;

use crate::audit_and_security::domain::{ClientId, PendingSetRepository};
use crate::shared_kernel::DomainError;

/// Implementación de [`PendingSetRepository`] mientras T-05/T-06 no creen
/// los SETs pendientes: no hay nada que descartar. Se sustituye por una
/// implementación real (memoria y PostgreSQL) en esas tareas.
pub(super) struct NoPendingSets;

#[async_trait]
impl PendingSetRepository for NoPendingSets {
	async fn discard_for_client(&mut self, _client_id: &ClientId) -> Result<u64, DomainError> {
		Ok(0)
	}
}
