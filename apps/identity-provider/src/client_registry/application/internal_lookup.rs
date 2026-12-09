//! API en proceso para otros bounded contexts (`authorization`,
//! `consent-and-grants`): consultar un cliente y verificar su secreto
//! (FR-085, FR-086, BR-019, D-18).
//!
//! Es asíncrona (los puertos de almacenamiento lo son, ADR-003) y lee siempre el estado vigente, sin cachés (BR-019). No pasa
//! por `AdminAuthenticator`: no es la API de administración. El registro no
//! decide el acceso: devuelve el estado y deja la decisión a `authorization`
//! (D-18).

use std::fmt;
use std::sync::Arc;

use super::ports::{SecretHasher, UnitOfWork};
use super::queries::{ClientDetail, ClientQueries};
use super::support::{Redacted, parse_client_id};
use crate::shared_kernel::DomainError;

/// Consulta un cliente por `client_id` con sus metadatos, estado y nivel de
/// confianza vigentes, sin el secreto (FR-085). Inexistente o mal formado →
/// `NotFound` (D-11).
pub struct LookupClient {
	queries: Arc<dyn ClientQueries>,
}

impl LookupClient {
	pub fn new(queries: Arc<dyn ClientQueries>) -> Self {
		Self { queries }
	}

	pub async fn handle(&self, raw_client_id: &str) -> Result<ClientDetail, DomainError> {
		let id = parse_client_id(raw_client_id)?;
		self.queries
			.get_client(&id)
			.await?
			.ok_or_else(|| DomainError::not_found("el cliente no existe"))
	}
}

/// Verificación de un `client_secret` presentado por otro contexto.
#[derive(Clone, Copy)]
pub struct VerifyClientSecretCommand<'a> {
	/// `client_id` sin validar: uno mal formado se trata como inexistente.
	pub client_id: &'a str,
	/// Secreto presentado en claro; `Debug` no lo imprime (NFR-003).
	pub secret: &'a str,
}

impl fmt::Debug for VerifyClientSecretCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("VerifyClientSecretCommand")
			.field("client_id", &self.client_id)
			.field("secret", &Redacted)
			.finish()
	}
}

/// Resultado de verificar un secreto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretVerification {
	/// Coincide con el `client_secret` vigente del cliente.
	Matches,
	/// No coincide con el vigente, o el cliente no tiene un secreto vigente
	/// (método sin secreto o cliente revocado).
	DoesNotMatch,
}

/// Responde si un secreto coincide con el vigente del cliente (FR-086,
/// BR-007), comparando hashes en tiempo constante.
///
/// - Cliente inexistente o `client_id` mal formado → `NotFound` (D-11).
/// - Cliente sin secreto (`none`, `private_key_jwt`) → `DoesNotMatch`.
/// - Cliente revocado → `DoesNotMatch`: la revocación es definitiva y desde
///   ese momento no hay credencial vigente (BR-019). Elección conservadora:
///   el SPEC no lo precisa.
/// - Cliente suspendido → compara como cualquier otro: el estado lo informa
///   `LookupClient` y decide `authorization` (D-18).
pub struct VerifyClientSecret {
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
}

impl VerifyClientSecret {
	pub fn new(uow: Arc<dyn UnitOfWork>, hasher: Arc<dyn SecretHasher>) -> Self {
		Self { uow, hasher }
	}

	pub async fn handle(
		&self,
		command: VerifyClientSecretCommand<'_>,
	) -> Result<SecretVerification, DomainError> {
		let id = parse_client_id(command.client_id)?;
		let presented = self.hasher.hash_client_secret(command.secret)?;
		// Transacción de solo lectura: se suelta sin confirmar y ve el estado
		// confirmado más reciente.
		let mut tx = self.uow.begin().await?;
		let client = tx
			.clients()
			.get(&id)
			.await?
			.ok_or_else(|| DomainError::not_found("el cliente no existe"))?;
		if client.status().is_terminal() || !client.secret_matches(&presented) {
			return Ok(SecretVerification::DoesNotMatch);
		}
		Ok(SecretVerification::Matches)
	}
}
