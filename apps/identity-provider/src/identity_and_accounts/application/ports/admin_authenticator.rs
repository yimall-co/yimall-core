//! ACL de autenticación del administrador de la API de este contexto
//! (decisión 5 del ODD; FR-062, FR-063, FR-064, FR-090, BR-021, BR-030).
//!
//! Es un puerto propio de `identity-and-accounts`: no comparte tipos con los
//! de los demás contextos (ADR-002).

use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::domain::AdministratorId;

/// Quién es el administrador autenticado (actor de la auditoría).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminIdentity {
	id: AdministratorId,
}

impl AdminIdentity {
	pub fn new(id: AdministratorId) -> Self {
		Self { id }
	}

	pub fn id(&self) -> &AdministratorId {
		&self.id
	}
}

/// Por qué no se autenticó a quien llama.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdminAuthError {
	/// Sin credencial o inválida (FR-063): 401 `unauthenticated`.
	#[error("no autenticado")]
	Unauthenticated,
	/// Administrador válido sin `acr` `mfa` (FR-090, RFC 9470): 401
	/// `insufficient_user_authentication` con `acr_values="mfa"`.
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// Cuenta autenticada que no es administradora (FR-064): 403 `forbidden`.
	#[error("no es administrador")]
	Forbidden,
	/// La dependencia no respondió: 503 `temporarily_unavailable`; la
	/// operación no se ejecuta (falla cerrado).
	#[error("la dependencia de autenticación no está disponible")]
	Unavailable,
}

/// Autentica al administrador. Recibe el valor crudo de la cabecera
/// `Authorization` (o `None` si falta). La aplicación rechaza la operación
/// sin ejecutarla si el resultado es un error.
#[async_trait]
pub trait AdminAuthenticator: Send + Sync {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AdminAuthenticator>();
	}

	#[test]
	fn the_identity_exposes_the_administrator_id() {
		let id = AdministratorId::parse("admin-1").unwrap();
		assert_eq!(AdminIdentity::new(id.clone()).id(), &id);
	}
}
