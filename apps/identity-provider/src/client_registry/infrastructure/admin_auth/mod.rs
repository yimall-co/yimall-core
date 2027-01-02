//! Autenticación del administrador con el token estático (D-19), solo para la puesta en marcha: con
//! `authorization` habilitado lo sustituye el access token de un administrador
//! con `mfa` (`authorization_acl`).

use std::fmt;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::client_registry::application::ports::{AdminAuthError, AdminAuthenticator};
use crate::shared_kernel::{bearer_token, constant_time_eq};

/// Adaptador provisional del puerto ACL `AdminAuthenticator` para la
/// puesta en marcha (FR-070, D-19, OQ-006).
///
/// Compara el SHA-256 del token presentado con el del token configurado en
/// tiempo constante (así la comparación no depende de la longitud del token
/// ni filtra por temporización dónde difiere). **Sin token configurado
/// deniega todo.** Un token estático no tiene identidad: cualquier fallo es
/// `Unauthenticated`, nunca `Forbidden`.
pub struct StaticTokenAdminAuthenticator {
	expected: Option<Vec<u8>>,
}

impl StaticTokenAdminAuthenticator {
	/// `configured_token` vacío o ausente deja la API de administración
	/// cerrada.
	pub fn new(configured_token: Option<&str>) -> Self {
		let expected = configured_token
			.filter(|token| !token.is_empty())
			.map(Self::digest);
		Self { expected }
	}

	fn digest(token: &str) -> Vec<u8> {
		Sha256::digest(token.as_bytes()).as_slice().to_vec()
	}
}

#[async_trait]
impl AdminAuthenticator for StaticTokenAdminAuthenticator {
	async fn authenticate(&self, authorization: Option<&str>) -> Result<(), AdminAuthError> {
		let denied = AdminAuthError::Unauthenticated;
		let expected = self.expected.as_deref().ok_or(denied)?;
		let presented = authorization.and_then(bearer_token).ok_or(denied)?;
		if constant_time_eq(&Self::digest(presented), expected) {
			Ok(())
		} else {
			Err(denied)
		}
	}
}

/// No imprime el token ni su hash (NFR-003).
impl fmt::Debug for StaticTokenAdminAuthenticator {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("StaticTokenAdminAuthenticator")
			.field("configured", &self.expected.is_some())
			.finish()
	}
}

#[cfg(test)]
mod tests;
