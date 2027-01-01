//! ACL hacia `identity-and-accounts` para autenticar al administrador de la
//! API de claves (decisión 7; FR-036, FR-039, BR-014).
//!
//! Es un puerto propio de `key-management`: no comparte tipos con el de
//! `client-registry` (cada contexto define su ACL y traduce a tipos propios).

use async_trait::async_trait;
use thiserror::Error;

use crate::key_management::domain::AdministratorId;

/// Quién es el administrador autenticado. Solo lleva el identificador que va
/// al evento de auditoría como actor (FR-037).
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

/// Por qué no se autenticó a quien llama (BR-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdminAuthError {
	/// Sin credencial o inválida (FR-036): 401 `unauthenticated`.
	#[error("no autenticado")]
	Unauthenticated,
	/// Autenticado por `identity-and-accounts` pero no es administrador
	/// (FR-036): 403 `forbidden`.
	#[error("no es administrador")]
	Forbidden,
	/// Cuenta administradora válida cuyo `acr` no es `mfa` (FR-039, RFC 9470):
	/// 401 `insufficient_user_authentication` con `acr_values="mfa"`.
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// La dependencia no respondió: 503; la operación no se ejecuta (falla
	/// cerrado).
	#[error("la dependencia de autenticación no está disponible")]
	Unavailable,
}

/// Autentica al administrador. Recibe el valor crudo de la cabecera
/// `Authorization` (o `None` si falta) y deja que `identity-and-accounts`
/// decida. La aplicación rechaza la operación sin ejecutarla si el resultado
/// es un error.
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
