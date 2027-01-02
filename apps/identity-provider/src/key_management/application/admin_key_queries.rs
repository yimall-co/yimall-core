//! Consultas del administrador: claves y eventos de auditoría (US-010,
//! FR-034, FR-035, FR-036, FR-039). Sin filtros ni paginación: US-010 no los
//! define.

use std::sync::Arc;

use super::ports::AdminAuthenticator;
use super::{KeyAdminError, KeyQueries, KeyView};
use crate::key_management::domain::AuditEvent;

/// Autentica al administrador antes de leer; las vistas no llevan material
/// privado (FR-032).
pub struct AdminKeyQueries {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn KeyQueries>,
}

impl AdminKeyQueries {
	pub fn new(authenticator: Arc<dyn AdminAuthenticator>, queries: Arc<dyn KeyQueries>) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	/// Todas las claves, también las expiradas, revocadas y descartadas
	/// (FR-034), de la más antigua a la más reciente.
	pub async fn keys(&self, authorization: Option<&str>) -> Result<Vec<KeyView>, KeyAdminError> {
		self.authenticator.authenticate(authorization).await?;
		Ok(self.queries.list_keys().await?)
	}

	/// Todos los eventos de auditoría, del más antiguo al más reciente
	/// (FR-035, BR-010).
	pub async fn events(
		&self,
		authorization: Option<&str>,
	) -> Result<Vec<AuditEvent>, KeyAdminError> {
		self.authenticator.authenticate(authorization).await?;
		Ok(self.queries.list_audit_events().await?)
	}
}
