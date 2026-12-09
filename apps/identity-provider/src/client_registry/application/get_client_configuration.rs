//! Caso de uso: leer el propio registro (RFC 7592, sección 2.1).

use std::fmt;
use std::sync::Arc;

use super::config::RegistryConfig;
use super::dto::ClientInformation;
use super::ports::{SecretHasher, UnitOfWork};
use super::support::{Redacted, authorize_client, bearer_hash};
use crate::shared_kernel::DomainError;

/// Lectura del endpoint de configuración del cliente.
#[derive(Clone, Copy)]
pub struct GetClientConfigurationQuery<'a> {
	/// `client_id` de la ruta, sin validar: uno mal formado se trata como
	/// inexistente (FR-067).
	pub client_id: &'a str,
	/// Registration access token presentado, si lo hay.
	pub bearer_token: Option<&'a str>,
}

/// El token Bearer no se imprime (NFR-003).
impl fmt::Debug for GetClientConfigurationQuery<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("GetClientConfigurationQuery")
			.field("client_id", &self.client_id)
			.field("bearer_token", &self.bearer_token.map(|_| Redacted))
			.finish()
	}
}

/// Devuelve los metadatos registrados con un registration access token
/// válido (FR-055). Nunca incluye el `client_secret` (FR-056, NFR-002) ni
/// un token nuevo: leer no rota nada.
///
/// Token inexistente, ajeno o de un cliente revocado → `Unauthenticated`
/// (FR-067, FR-068); cliente suspendido → `Forbidden` (FR-069).
pub struct GetClientConfiguration {
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
	config: Arc<RegistryConfig>,
}

impl GetClientConfiguration {
	pub fn new(
		uow: Arc<dyn UnitOfWork>,
		hasher: Arc<dyn SecretHasher>,
		config: Arc<RegistryConfig>,
	) -> Self {
		Self {
			uow,
			hasher,
			config,
		}
	}

	pub async fn handle(
		&self,
		query: GetClientConfigurationQuery<'_>,
	) -> Result<ClientInformation, DomainError> {
		let token = bearer_hash(self.hasher.as_ref(), query.bearer_token)?;
		// Transacción de solo lectura: se suelta sin confirmar.
		let mut tx = self.uow.begin().await?;
		let client = authorize_client(&mut *tx, query.client_id, &token).await?;
		Ok(ClientInformation::new(
			&client,
			self.config.registration_client_uri(client.id()),
			None,
			None,
		))
	}
}
