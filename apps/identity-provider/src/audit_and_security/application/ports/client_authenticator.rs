//! ACL hacia `authorization` para autenticar al cliente receptor de la API de
//! streams (decisión 14; FR-037, FR-083, BR-020).
//!
//! Puerto propio de `audit-and-security`: no comparte tipos con los ACL de
//! otros contextos ni con [`AdminAuthenticator`](super::AdminAuthenticator).

use async_trait::async_trait;
use thiserror::Error;

use crate::audit_and_security::domain::ClientId;

/// Cliente autenticado con el scope `ssf.manage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
	client_id: ClientId,
}

impl ClientIdentity {
	pub fn new(client_id: ClientId) -> Self {
		Self { client_id }
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}
}

/// Por qué no se autenticó al cliente (FR-037, FR-083).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClientAuthError {
	/// Sin access token, o inactivo: 401 `unauthenticated`.
	#[error("no autenticado")]
	Unauthenticated,
	/// Token activo sin el scope `ssf.manage`: 403 `forbidden`.
	#[error("el token no tiene el scope ssf.manage")]
	Forbidden,
	/// La introspección no respondió a tiempo (2 s, FR-083): 503
	/// `temporarily_unavailable`; la operación no se ejecuta (falla cerrado).
	#[error("la dependencia de autenticación no está disponible")]
	Unavailable,
}

/// Valida el access token del cliente (`client_credentials`). Recibe el
/// valor crudo de `Authorization` (o `None` si falta).
#[async_trait]
pub trait ClientAuthenticator: Send + Sync {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<ClientIdentity, ClientAuthError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn ClientAuthenticator>();
	}
}
