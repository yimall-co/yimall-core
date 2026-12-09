//! ACL hacia `identity-and-accounts` para autenticar al administrador de la
//! API de este contexto (decisión 3; FR-008, FR-083, BR-003).
//!
//! Es un puerto propio de `audit-and-security`: no comparte tipos con los de
//! `client-registry` ni `key-management` (cada contexto define su ACL).

use async_trait::async_trait;
use thiserror::Error;

use crate::audit_and_security::domain::AdministratorId;

/// Quién es el administrador autenticado. Lo usará la auditoría propia como
/// actor (US-022).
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

/// Por qué no se autenticó a quien llama (FR-008, FR-083).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdminAuthError {
	/// Sin credencial o inválida: 401 `unauthenticated`.
	#[error("no autenticado")]
	Unauthenticated,
	/// Administrador válido sin `acr` `mfa` (RFC 9470): 401
	/// `insufficient_user_authentication` con `WWW-Authenticate` y
	/// `acr_values="mfa"`.
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// Cuenta activa que no es administradora: 403 `forbidden`.
	#[error("no es administrador")]
	Forbidden,
	/// La dependencia no respondió a tiempo (2 s, FR-083): 503
	/// `temporarily_unavailable`; la operación no se ejecuta (falla cerrado).
	#[error("la dependencia de autenticación no está disponible")]
	Unavailable,
}

/// Autentica al administrador. Recibe el valor crudo de la cabecera
/// `Authorization` (o `None` si falta). La aplicación rechaza la operación sin
/// ejecutarla si el resultado es un error.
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
