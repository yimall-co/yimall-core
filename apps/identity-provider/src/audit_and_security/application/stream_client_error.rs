//! Rechazos de la API de streams del cliente receptor.

use super::ports::{ClientAuthError, EligibilityError};
use crate::audit_and_security::domain::StreamError;
use crate::shared_kernel::DomainError;

/// Por qué una operación del cliente no se ejecutó (FR-037 a FR-045,
/// FR-071, FR-083). El borde HTTP lo traduce a código y cuerpo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamClientError {
	/// 401 `unauthenticated`.
	Unauthenticated,
	/// 403 `forbidden`: sin el scope, cliente no elegible o estado que el
	/// cliente no puede cambiar (FR-071).
	Forbidden,
	/// 503 `temporarily_unavailable`: la dependencia de autenticación o de
	/// elegibilidad no respondió (FR-083).
	AuthenticationUnavailable,
	/// 404 `not_found`: el cliente no tiene stream (FR-040).
	NotFound,
	/// 409 `conflict`: ya tiene un stream (FR-039).
	Conflict,
	/// 409 `stream_not_enabled`: se pidió verificación de un stream que no
	/// está `enabled`.
	NotEnabled,
	/// 409 `stream_not_poll`: se pidió poll a un cliente cuyo stream es push.
	NotPoll,
	/// 400 `invalid_request`: el campo indicado es inválido o falta.
	InvalidRequest(&'static str),
	/// Fallo de almacenamiento o de emisión: 503 genérico, sin detalle.
	Unavailable(String),
}

impl From<ClientAuthError> for StreamClientError {
	fn from(error: ClientAuthError) -> Self {
		match error {
			ClientAuthError::Unauthenticated => Self::Unauthenticated,
			ClientAuthError::Forbidden => Self::Forbidden,
			ClientAuthError::Unavailable => Self::AuthenticationUnavailable,
		}
	}
}

impl From<EligibilityError> for StreamClientError {
	fn from(error: EligibilityError) -> Self {
		match error {
			EligibilityError::Ineligible => Self::Forbidden,
			EligibilityError::Unavailable => Self::AuthenticationUnavailable,
		}
	}
}

impl From<StreamError> for StreamClientError {
	fn from(error: StreamError) -> Self {
		match error {
			StreamError::DisabledByAdministrator | StreamError::SuspendedClient => Self::Forbidden,
			StreamError::InvalidDelivery(invalid) => Self::InvalidRequest(invalid.field()),
		}
	}
}

impl From<DomainError> for StreamClientError {
	fn from(error: DomainError) -> Self {
		Self::Unavailable(error.to_string())
	}
}
