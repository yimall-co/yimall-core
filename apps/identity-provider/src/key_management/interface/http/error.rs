//! Único adaptador que traduce errores del contexto a HTTP.
//!
//! Ninguna respuesta incluye detalles internos ni material (NFR-001): los
//! fallos de almacenamiento llevan un mensaje genérico.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::key_management::application::{DiscoveryError, KeyAdminError};
use crate::shared_kernel::DomainError;

/// Error de un handler.
#[derive(Debug)]
pub(super) enum ApiError {
	Domain(DomainError),
	Discovery(DiscoveryError),
	/// Rechazo de la API de administración (BR-014).
	Admin(KeyAdminError),
}

impl From<DomainError> for ApiError {
	fn from(error: DomainError) -> Self {
		Self::Domain(error)
	}
}

impl From<DiscoveryError> for ApiError {
	fn from(error: DiscoveryError) -> Self {
		Self::Discovery(error)
	}
}

impl From<KeyAdminError> for ApiError {
	fn from(error: KeyAdminError) -> Self {
		Self::Admin(error)
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		match self {
			Self::Domain(error) => {
				// El detalle es interno: va al registro de operación, nunca a
				// la respuesta.
				tracing::error!("error interno del servicio: {error}");
				unavailable("el servicio no puede atender la solicitud ahora; reintente más tarde")
			}
			// FR-038, FR-041: un contexto nunca entregó sus campos.
			Self::Discovery(DiscoveryError::NeverDelivered { missing }) => {
				let names: Vec<&str> = missing.iter().map(|c| c.as_str()).collect();
				tracing::warn!(
					"documento de descubrimiento no disponible: sin campos de {names:?}"
				);
				unavailable("el documento no está disponible todavía; reintente más tarde")
			}
			// Decisión 23: ningún contexto aporta campos al documento.
			Self::Discovery(DiscoveryError::NotConfigured) => json_error(
				StatusCode::NOT_FOUND,
				"not_found",
				"el documento no está disponible: ningún contexto lo configura",
			),
			Self::Admin(error) => admin_response(error),
		}
	}
}

/// `WWW-Authenticate` de FR-039 (RFC 9470, sección 3).
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

/// BR-014: cuerpo `{error, error_description}` con los códigos y errores de
/// la API de administración. Las descripciones son fijas: no repiten
/// entradas del cliente ni detalles internos (NFR-001).
fn admin_response(error: KeyAdminError) -> Response {
	match error {
		KeyAdminError::Unauthenticated => challenge(
			json_error(
				StatusCode::UNAUTHORIZED,
				"unauthenticated",
				"falta la credencial de administrador o no es válida",
			),
			"Bearer",
		),
		KeyAdminError::InsufficientUserAuthentication => challenge(
			json_error(
				StatusCode::UNAUTHORIZED,
				"insufficient_user_authentication",
				"se requiere autenticación de múltiples factores (acr=mfa)",
			),
			MFA_CHALLENGE,
		),
		KeyAdminError::Forbidden => json_error(
			StatusCode::FORBIDDEN,
			"forbidden",
			"la cuenta autenticada no es administradora",
		),
		KeyAdminError::UnsupportedAlgorithm => json_error(
			StatusCode::BAD_REQUEST,
			"unsupported_algorithm",
			"el algoritmo no es uno de los admitidos",
		),
		KeyAdminError::NotFound => {
			json_error(StatusCode::NOT_FOUND, "not_found", "la clave no existe")
		}
		KeyAdminError::RotationInProgress => json_error(
			StatusCode::CONFLICT,
			"rotation_in_progress",
			"el algoritmo ya tiene una clave siguiente: hay una rotación en curso",
		),
		KeyAdminError::KeyNotRevocable => json_error(
			StatusCode::CONFLICT,
			"key_not_revocable",
			"la clave está expirada, revocada o descartada",
		),
		KeyAdminError::CustodyUnavailable => {
			tracing::warn!(
				"operación de administración rechazada: custodia no disponible (FR-033)"
			);
			unavailable("la custodia de claves no está disponible; reintente más tarde")
		}
		KeyAdminError::Unavailable(detail) => {
			tracing::error!("error interno del servicio: {detail}");
			unavailable("el servicio no puede atender la solicitud ahora; reintente más tarde")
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
	(
		StatusCode::SERVICE_UNAVAILABLE,
		Json(json!({
			"error": "temporarily_unavailable",
			"error_description": description,
		})),
	)
		.into_response()
}
