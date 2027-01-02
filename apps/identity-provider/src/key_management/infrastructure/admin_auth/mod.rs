//! Autenticación del administrador de `key-management` con el token
//! estático, solo para la puesta en marcha: con
//! `authorization` habilitado lo sustituye el access token de un administrador
//! con `mfa` (`administrator_acl`).

use std::fmt;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::key_management::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use crate::key_management::domain::AdministratorId;
use crate::shared_kernel::{bearer_token, constant_time_eq};

/// Identificador que un token estático aporta como actor de la auditoría: un
/// token compartido no tiene identidad propia (decisión menor de T-03).
pub const STATIC_ADMIN_ID: &str = "static-admin-token";

/// Adaptador provisional del puerto `AdminAuthenticator` con el token
/// estático `IDP_ADMIN_TOKEN` (el mismo que usa `client-registry`).
///
/// **Desviación documentada de FR-039.** Un token estático no lleva `acr` ni
/// MFA real: este adaptador nunca produce `InsufficientUserAuthentication`
/// (aunque el puerto lo modela) ni `Forbidden`: todo fallo es
/// `Unauthenticated`. Por eso no se usa
/// con `authorization` habilitado.
///
/// Compara el SHA-256 del token presentado con el del configurado en tiempo
/// constante. **Sin token configurado deniega todo.**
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
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		let denied = AdminAuthError::Unauthenticated;
		let expected = self.expected.as_deref().ok_or(denied)?;
		let presented = authorization.and_then(bearer_token).ok_or(denied)?;
		if !constant_time_eq(&Self::digest(presented), expected) {
			return Err(denied);
		}
		let id = AdministratorId::parse(STATIC_ADMIN_ID).map_err(|_| denied)?;
		Ok(AdminIdentity::new(id))
	}
}

/// No imprime el token ni su hash (NFR-001).
impl fmt::Debug for StaticTokenAdminAuthenticator {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("StaticTokenAdminAuthenticator")
			.field("configured", &self.expected.is_some())
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const TOKEN: &str = "token-de-administracion-0123456789";

	fn authenticator() -> StaticTokenAdminAuthenticator {
		StaticTokenAdminAuthenticator::new(Some(TOKEN))
	}

	// Sin token configurado se deniega todo, también una credencial plausible
	#[tokio::test]
	async fn without_a_configured_token_everything_is_denied() {
		for configured in [None, Some("")] {
			let acl = StaticTokenAdminAuthenticator::new(configured);
			for header in [
				None,
				Some(""),
				Some("Bearer"),
				Some(&*format!("Bearer {TOKEN}")),
			] {
				assert_eq!(
					acl.authenticate(header).await,
					Err(AdminAuthError::Unauthenticated)
				);
			}
		}
	}

	// FR-036: el token configurado autentica (esquema insensible a mayúsculas)
	// y aporta el identificador estático como actor
	#[tokio::test]
	async fn the_configured_token_authenticates_as_the_static_administrator() {
		let acl = authenticator();
		for scheme in ["Bearer", "bearer", "BEARER"] {
			let identity = acl
				.authenticate(Some(&format!("{scheme} {TOKEN}")))
				.await
				.unwrap();
			assert_eq!(identity.id().as_str(), STATIC_ADMIN_ID, "{scheme}");
		}
	}

	// FR-036 / FR-039 (desviación): todo lo demás es `Unauthenticated`; nunca
	// `Forbidden` ni `InsufficientUserAuthentication`
	#[tokio::test]
	async fn anything_else_is_unauthenticated_and_never_forbidden_or_mfa() {
		let acl = authenticator();
		for header in [
			None,
			Some(""),
			Some("Bearer "),
			Some("Bearer otro-token"),
			Some(&*format!("Basic {TOKEN}")),
			Some(TOKEN),
			Some(&*format!("Bearer {TOKEN}x")),
			Some(&*format!("Bearer {}", &TOKEN[1..])),
			Some(&*format!("Bearer {TOKEN} extra")),
		] {
			assert_eq!(
				acl.authenticate(header).await,
				Err(AdminAuthError::Unauthenticated),
				"{header:?}"
			);
		}
	}

	// NFR-001: el `Debug` no revela el token configurado
	#[test]
	fn debug_does_not_reveal_the_token() {
		let rendered = format!("{:?}", authenticator());
		assert!(!rendered.contains(TOKEN), "{rendered}");
		assert!(!rendered.contains("token-de"), "{rendered}");
	}
}
