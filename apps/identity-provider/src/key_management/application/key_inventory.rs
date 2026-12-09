//! Consulta interna del inventario de claves (US-001, FR-001, FR-002).

use std::sync::Arc;

use super::{KeyQueries, KeyView};
use crate::key_management::domain::{Algorithm, AuditEvent, KeyStatus};
use crate::shared_kernel::DomainError;

/// Inventario de claves para uso interno del contexto y de los demás
/// contextos del Identity Provider. No autentica: la API de administración
/// autenticada es `AdminKeyQueries`.
pub struct KeyInventory {
	queries: Arc<dyn KeyQueries>,
}

impl KeyInventory {
	pub fn new(queries: Arc<dyn KeyQueries>) -> Self {
		Self { queries }
	}

	/// Todas las claves, sin material privado (FR-032, FR-034).
	pub async fn keys(&self) -> Result<Vec<KeyView>, DomainError> {
		self.queries.list_keys().await
	}

	/// La clave activa de un algoritmo, si existe (FR-001, FR-002).
	pub async fn active_key(&self, algorithm: Algorithm) -> Result<Option<KeyView>, DomainError> {
		Ok(self
			.queries
			.list_keys()
			.await?
			.into_iter()
			.find(|key| key.algorithm == algorithm && key.status == KeyStatus::Active))
	}

	/// Eventos de auditoría del ciclo de vida (FR-035, FR-037).
	pub async fn audit_events(&self) -> Result<Vec<AuditEvent>, DomainError> {
		self.queries.list_audit_events().await
	}
}
