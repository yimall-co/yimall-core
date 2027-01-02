//! Único adaptador que traduce errores del contexto a HTTP.
//!
//! Ninguna respuesta incluye detalles internos ni valores recibidos
//! (NFR-005): los fallos de almacenamiento llevan un mensaje genérico.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::audit_and_security::application::{AuditAdminError, StreamClientError};

/// Error de un handler.
#[derive(Debug)]
pub(super) struct ApiError(AuditAdminError);

impl From<AuditAdminError> for ApiError {
	fn from(error: AuditAdminError) -> Self {
		Self(error)
	}
}

/// `WWW-Authenticate` de FR-008 (RFC 9470, sección 3).
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		match self.0 {
			AuditAdminError::Unauthenticated => challenge(
				json_error(
					StatusCode::UNAUTHORIZED,
					"unauthenticated",
					"falta la credencial de administrador o no es válida",
				),
				"Bearer",
			),
			AuditAdminError::InsufficientUserAuthentication => challenge(
				json_error(
					StatusCode::UNAUTHORIZED,
					"insufficient_user_authentication",
					"se requiere autenticación de múltiples factores (acr=mfa)",
				),
				MFA_CHALLENGE,
			),
			AuditAdminError::Forbidden => json_error(
				StatusCode::FORBIDDEN,
				"forbidden",
				"la cuenta autenticada no es administradora",
			),
			AuditAdminError::AuthenticationUnavailable => {
				tracing::warn!(
					"operación de administración rechazada: autenticación no disponible"
				);
				unavailable("no se pudo comprobar al administrador; reintente más tarde")
			}
			AuditAdminError::NotFound => json_error(
				StatusCode::NOT_FOUND,
				"not_found",
				"la IP no tiene un bloqueo vigente",
			),
			AuditAdminError::StreamNotFound => json_error(
				StatusCode::NOT_FOUND,
				"not_found",
				"el cliente no tiene stream",
			),
			AuditAdminError::InvalidRequest(invalid) => json_error(
				StatusCode::BAD_REQUEST,
				"invalid_request",
				&format!(
					"el parámetro «{}» tiene un formato inválido",
					invalid.parameter
				),
			),
			AuditAdminError::Unavailable(detail) => {
				// El detalle es interno: va al registro de operación, nunca a
				// la respuesta.
				tracing::error!("error interno del servicio: {detail}");
				unavailable("el servicio no puede atender la solicitud ahora; reintente más tarde")
			}
		}
	}
}

/// Error de un handler de la API de streams del cliente.
#[derive(Debug)]
pub(super) struct StreamApiError(StreamClientError);

impl From<StreamClientError> for StreamApiError {
	fn from(error: StreamClientError) -> Self {
		Self(error)
	}
}

impl IntoResponse for StreamApiError {
	fn into_response(self) -> Response {
		match self.0 {
			StreamClientError::Unauthenticated => challenge(
				json_error(
					StatusCode::UNAUTHORIZED,
					"unauthenticated",
					"falta el access token o no es válido",
				),
				"Bearer",
			),
			StreamClientError::Forbidden => json_error(
				StatusCode::FORBIDDEN,
				"forbidden",
				"la operación no está permitida para este cliente o stream",
			),
			StreamClientError::AuthenticationUnavailable => {
				tracing::warn!("operación de stream rechazada: dependencia no disponible");
				unavailable("no se pudo comprobar al cliente; reintente más tarde")
			}
			StreamClientError::NotFound => json_error(
				StatusCode::NOT_FOUND,
				"not_found",
				"el cliente no tiene stream",
			),
			StreamClientError::Conflict => json_error(
				StatusCode::CONFLICT,
				"conflict",
				"el cliente ya tiene un stream",
			),
			StreamClientError::NotEnabled => json_error(
				StatusCode::CONFLICT,
				"stream_not_enabled",
				"el stream no está habilitado",
			),
			StreamClientError::NotPoll => json_error(
				StatusCode::CONFLICT,
				"stream_not_poll",
				"el stream del cliente no usa entrega poll",
			),
			StreamClientError::InvalidRequest(field) => json_error(
				StatusCode::BAD_REQUEST,
				"invalid_request",
				&format!("el campo «{field}» falta o tiene un formato inválido"),
			),
			StreamClientError::Unavailable(detail) => {
				tracing::error!("error interno del servicio: {detail}");
				unavailable("el servicio no puede atender la solicitud ahora; reintente más tarde")
			}
		}
	}
}

fn challenge(mut response: Response, value: &'static str) -> Response {
	response
		.headers_mut()
		.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static(value));
	response
}

fn json_error(status: StatusCode, code: &str, description: &str) -> Response {
	(
		status,
		Json(json!({"error": code, "error_description": description})),
	)
		.into_response()
}

fn unavailable(description: &str) -> Response {
	json_error(
		StatusCode::SERVICE_UNAVAILABLE,
		"temporarily_unavailable",
		description,
	)
}
