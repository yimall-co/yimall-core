//! Consultas de la API de administración (US-016): lista de clientes, detalle
//! y eventos de auditoría. Cada una autentica al administrador antes de leer
//! (FR-070) y usa el puerto de lectura `ClientQueries`, que devuelve DTOs sin
//! secretos (NFR-002).

use std::sync::Arc;

use super::admin_command::AdminClientCommand;
use super::ports::AdminAuthenticator;
use super::queries::{AuditEventView, ClientDetail, ClientQueries, ClientSummary};
use super::support::parse_client_id;
use crate::shared_kernel::DomainError;

/// Lista de clientes con su resumen (FR-073), también los revocados (BR-010).
pub struct ListClients {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn ClientQueries>,
}

impl ListClients {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn ClientQueries>,
	) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	pub async fn handle(
		&self,
		authorization_header: Option<&str>,
	) -> Result<Vec<ClientSummary>, DomainError> {
		self.authenticator.authenticate(authorization_header)?;
		self.queries.list_clients().await
	}
}

/// Detalle de un cliente (FR-074): metadatos, estado, nivel y origen, sin el
/// `client_secret`. Inexistente o `client_id` mal formado → `NotFound` (D-11).
pub struct GetClientDetail {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn ClientQueries>,
}

impl GetClientDetail {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn ClientQueries>,
	) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientDetail, DomainError> {
		self.authenticator
			.authenticate(command.authorization_header)?;
		let id = parse_client_id(command.client_id)?;
		self.queries
			.get_client(&id)
			.await?
			.ok_or_else(|| DomainError::not_found("el cliente no existe"))
	}
}

/// Todos los eventos de auditoría ordenados por instante, sin filtros ni
/// paginación (FR-091, FR-089, D-17).
pub struct ListAuditEvents {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn ClientQueries>,
}

impl ListAuditEvents {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn ClientQueries>,
	) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	pub async fn handle(
		&self,
		authorization_header: Option<&str>,
	) -> Result<Vec<AuditEventView>, DomainError> {
		self.authenticator.authenticate(authorization_header)?;
		self.queries.list_audit_events().await
	}
}
