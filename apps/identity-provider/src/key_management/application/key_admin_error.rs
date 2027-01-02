//! Rechazos de la API de administración de claves (BR-014, FR-016, FR-020,
//! FR-036, FR-039). Tipado y **sin HTTP**: el adaptador de borde lo traduce.

use thiserror::Error;

use super::ports::AdminAuthError;
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeyAdminError {
	/// 401 `unauthenticated` (FR-036).
	#[error("no autenticado")]
	Unauthenticated,
	/// 403 `forbidden` (FR-036).
	#[error("no es administrador")]
	Forbidden,
	/// 401 `insufficient_user_authentication` (FR-039, RFC 9470).
	#[error("autenticación insuficiente: se requiere mfa")]
	InsufficientUserAuthentication,
	/// 400 `unsupported_algorithm` (FR-020).
	#[error("algoritmo no admitido")]
	UnsupportedAlgorithm,
	/// 404 `not_found`: `kid` inexistente (FR-020).
	#[error("la clave no existe")]
	NotFound,
	/// 409 `rotation_in_progress`: ya hay una clave siguiente (FR-016).
	#[error("hay una rotación en curso")]
	RotationInProgress,
	/// 409 `key_not_revocable`: clave expirada, revocada o descartada
	/// (FR-020).
	#[error("la clave no se puede revocar")]
	KeyNotRevocable,
	/// Modo degradado (FR-033): no se puede generar clave. 503.
	#[error("custodia de claves no disponible")]
	CustodyUnavailable,
	/// Falló el almacenamiento o la generación. 503; el detalle es interno.
	#[error("servicio no disponible: {0}")]
	Unavailable(DomainError),
}

impl From<AdminAuthError> for KeyAdminError {
	fn from(error: AdminAuthError) -> Self {
		match error {
			AdminAuthError::Unauthenticated => Self::Unauthenticated,
			AdminAuthError::Forbidden => Self::Forbidden,
			AdminAuthError::InsufficientUserAuthentication => Self::InsufficientUserAuthentication,
			AdminAuthError::Unavailable => Self::Unavailable(DomainError::unavailable(
				"no se pudo comprobar al administrador",
			)),
		}
	}
}

impl From<DomainError> for KeyAdminError {
	fn from(error: DomainError) -> Self {
		Self::Unavailable(error)
	}
}
