//! ACL hacia `identity-and-accounts` para autenticar al administrador.

use async_trait::async_trait;
use thiserror::Error;

/// Por qué no se autenticó a quien llama (BR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdminAuthError {
	/// Sin credencial o inválida (FR-070).
	#[error("no autenticado")]
	Unauthenticated,
	/// Autenticado por `identity-and-accounts`, pero no es administrador
	/// (FR-070).
	#[error("no es administrador")]
	Forbidden,
	/// Administrador activo cuyo `acr` no es `mfa` (FR-096, RFC 9470).
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// No se pudo comprobar: se deniega sin afirmar nada de la credencial.
	#[error("comprobación no disponible")]
	Unavailable,
}

/// Autentica al administrador de la API de administración (FR-070).
///
/// Recibe el valor crudo de la cabecera `Authorization` (o `None` si falta).
/// La aplicación rechaza la operación sin ejecutarla si el resultado es un
/// error.
#[async_trait]
pub trait AdminAuthenticator: Send + Sync {
	async fn authenticate(&self, authorization: Option<&str>) -> Result<(), AdminAuthError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AdminAuthenticator>();
	}
}
