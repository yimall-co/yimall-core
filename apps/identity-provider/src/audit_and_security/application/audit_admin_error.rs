//! Rechazos de la API de administración de este contexto.

use super::central_event_filters::InvalidFilter;
use super::ports::AdminAuthError;
use crate::shared_kernel::DomainError;

/// Por qué una operación de administración no se ejecutó (FR-007, FR-008,
/// FR-083). El borde HTTP lo traduce a código y cuerpo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditAdminError {
	/// 401 `unauthenticated`.
	Unauthenticated,
	/// 401 `insufficient_user_authentication` con `acr_values="mfa"`.
	InsufficientUserAuthentication,
	/// 403 `forbidden`.
	Forbidden,
	/// 503 `temporarily_unavailable`: la autenticación no respondió (FR-083).
	AuthenticationUnavailable,
	/// 400 `invalid_request`: un filtro con formato inválido (FR-007).
	InvalidRequest(InvalidFilter),
	/// 404 `not_found`: la IP no tiene un bloqueo vigente (FR-027).
	NotFound,
	/// 404 `not_found`: el cliente no tiene stream (FR-047, FR-048).
	StreamNotFound,
	/// Fallo de almacenamiento: 503 genérico, sin detalle hacia fuera.
	Unavailable(String),
}

impl From<AdminAuthError> for AuditAdminError {
	fn from(error: AdminAuthError) -> Self {
		match error {
			AdminAuthError::Unauthenticated => Self::Unauthenticated,
			AdminAuthError::InsufficientUserAuthentication => Self::InsufficientUserAuthentication,
			AdminAuthError::Forbidden => Self::Forbidden,
			AdminAuthError::Unavailable => Self::AuthenticationUnavailable,
		}
	}
}

impl From<InvalidFilter> for AuditAdminError {
	fn from(error: InvalidFilter) -> Self {
		Self::InvalidRequest(error)
	}
}

impl From<DomainError> for AuditAdminError {
	fn from(error: DomainError) -> Self {
		Self::Unavailable(error.to_string())
	}
}
