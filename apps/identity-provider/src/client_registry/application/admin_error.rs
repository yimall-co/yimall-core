//! Rechazos de la API de administración (BR-022).

use thiserror::Error;

use super::ports::AdminAuthError;
use crate::shared_kernel::DomainError;

/// Por qué se rechazó una operación de administración. El borde lo traduce a
/// los códigos de BR-022.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdminError {
	/// Sin credencial o inválida (FR-070).
	#[error("no autenticado")]
	Unauthenticated,
	/// Administrador que se autenticó sin `mfa` (FR-096, RFC 9470).
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// Autenticado, pero no es administrador (FR-070).
	#[error("no es administrador")]
	Forbidden,
	/// Solicitud mal formada.
	#[error("solicitud mal formada")]
	InvalidRequest,
	/// El cliente o el initial access token no existe (FR-094).
	#[error("no existe")]
	NotFound,
	/// El estado actual no admite la operación (FR-078, FR-079).
	#[error("transición de estado inválida")]
	InvalidStateTransition,
	/// El método de autenticación del cliente no usa secreto (FR-084).
	#[error("el cliente no tiene secreto")]
	ClientHasNoSecret,
	/// Falló una dependencia. El detalle es interno: va al registro de
	/// operación, nunca a la respuesta.
	#[error("no disponible: {0}")]
	Unavailable(String),
}

impl From<AdminAuthError> for AdminError {
	fn from(error: AdminAuthError) -> Self {
		match error {
			AdminAuthError::Unauthenticated => Self::Unauthenticated,
			AdminAuthError::InsufficientUserAuthentication => Self::InsufficientUserAuthentication,
			AdminAuthError::Forbidden => Self::Forbidden,
			AdminAuthError::Unavailable => {
				Self::Unavailable("no se pudo comprobar al administrador".to_owned())
			}
		}
	}
}

impl From<DomainError> for AdminError {
	fn from(error: DomainError) -> Self {
		match error {
			DomainError::Unauthenticated { .. } => Self::Unauthenticated,
			DomainError::Forbidden { .. } => Self::Forbidden,
			DomainError::InvalidArgument { .. } => Self::InvalidRequest,
			DomainError::NotFound { .. } => Self::NotFound,
			DomainError::Conflict { .. } => Self::InvalidStateTransition,
			DomainError::Unavailable { detail } => Self::Unavailable(detail),
			error @ DomainError::RateLimited { .. } => Self::Unavailable(error.to_string()),
		}
	}
}
