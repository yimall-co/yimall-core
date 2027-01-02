//! Único adaptador que traduce errores a HTTP (D-11, BR-022).
//!
//! Ninguna respuesta incluye secretos, tokens ni detalles internos
//! (NFR-003): los fallos de autenticación llevan un cuerpo fijo y los de
//! almacenamiento un mensaje genérico.

use axum::Json;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::client_registry::application::AdminError;
use crate::shared_kernel::{ArgumentKind, DomainError};

/// Error de un handler.
#[derive(Debug)]
pub(super) enum ApiError {
	/// `/register` y `/register/*` (RFC 7591/7592, RFC 6750).
	Registration(DomainError),
	/// `/admin/*` (BR-022).
	Admin(AdminError),
	/// No se pudo leer el cuerpo (demasiado grande o ilegible).
	Body { status: StatusCode },
}

impl ApiError {
	pub(super) fn body(rejection: &BytesRejection) -> Self {
		Self::Body {
			status: rejection.status(),
		}
	}
}

impl From<DomainError> for ApiError {
	fn from(error: DomainError) -> Self {
		Self::Registration(error)
	}
}

impl From<AdminError> for ApiError {
	fn from(error: AdminError) -> Self {
		Self::Admin(error)
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		match self {
			Self::Registration(error) => registration_response(error),
			Self::Admin(error) => admin_response(error),
			Self::Body { status } => {
				let description = if status == StatusCode::PAYLOAD_TOO_LARGE {
					"el cuerpo supera el tamaño máximo permitido"
				} else {
					"no se pudo leer el cuerpo de la solicitud"
				};
				(
					status,
					Json(json!({
						"error": "invalid_client_metadata",
						"error_description": description,
					})),
				)
					.into_response()
			}
		}
	}
}

/// `WWW-Authenticate` de FR-096 (RFC 9470, sección 3).
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

/// BR-022. Las descripciones son fijas: no repiten entradas del cliente ni
/// detalles internos (NFR-003).
fn admin_response(error: AdminError) -> Response {
	let (status, code, description) = match error {
		AdminError::Unauthenticated => (
			StatusCode::UNAUTHORIZED,
			"unauthenticated",
			"falta la credencial de administrador o no es válida",
		),
		AdminError::InsufficientUserAuthentication => (
			StatusCode::UNAUTHORIZED,
			"insufficient_user_authentication",
			"se requiere autenticación de múltiples factores (acr=mfa)",
		),
		AdminError::Forbidden => (
			StatusCode::FORBIDDEN,
			"forbidden",
			"la cuenta autenticada no es administradora",
		),
		AdminError::InvalidRequest => (
			StatusCode::BAD_REQUEST,
			"invalid_request",
			"la solicitud está mal formada",
		),
		AdminError::NotFound => (StatusCode::NOT_FOUND, "not_found", "el recurso no existe"),
		AdminError::InvalidStateTransition => (
			StatusCode::CONFLICT,
			"invalid_state_transition",
			"el estado actual del recurso no admite la operación",
		),
		AdminError::ClientHasNoSecret => (
			StatusCode::CONFLICT,
			"client_has_no_secret",
			"el método de autenticación del cliente no usa client_secret",
		),
		AdminError::Unavailable(detail) => return unavailable(&detail),
	};
	let challenge = match code {
		"unauthenticated" => Some("Bearer"),
		"insufficient_user_authentication" => Some(MFA_CHALLENGE),
		_ => None,
	};
	let mut response = json_error(status, code, Some(description));
	if let Some(challenge) = challenge {
		response.headers_mut().insert(
			header::WWW_AUTHENTICATE,
			HeaderValue::from_static(challenge),
		);
	}
	response
}

fn registration_response(error: DomainError) -> Response {
	match error {
		DomainError::InvalidArgument { kind, detail } => {
			json_error(StatusCode::BAD_REQUEST, argument_code(kind), Some(&detail))
		}
		DomainError::Unauthenticated { .. } => {
			let mut response = json_error(StatusCode::UNAUTHORIZED, "invalid_token", None);
			response.headers_mut().insert(
				header::WWW_AUTHENTICATE,
				HeaderValue::from_static(r#"Bearer error="invalid_token""#),
			);
			response
		}
		DomainError::Forbidden { detail } => {
			json_error(StatusCode::FORBIDDEN, "access_denied", Some(&detail))
		}
		DomainError::NotFound { detail } => {
			json_error(StatusCode::NOT_FOUND, "not_found", Some(&detail))
		}
		DomainError::Conflict { detail } => {
			json_error(StatusCode::CONFLICT, "conflict", Some(&detail))
		}
		DomainError::RateLimited { retry_after_secs } => {
			let mut response = json_error(StatusCode::TOO_MANY_REQUESTS, "too_many_requests", None);
			response
				.headers_mut()
				.insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
			response
		}
		DomainError::Unavailable { detail } => unavailable(&detail),
	}
}

/// El detalle es interno (p. ej. del almacenamiento): va al registro de
/// operación, nunca a la respuesta.
fn unavailable(detail: &str) -> Response {
	tracing::error!("error interno del servicio: {detail}");
	json_error(
		StatusCode::SERVICE_UNAVAILABLE,
		"temporarily_unavailable",
		Some("el servicio no puede atender la solicitud ahora; reintente más tarde"),
	)
}

fn argument_code(kind: ArgumentKind) -> &'static str {
	match kind {
		ArgumentKind::InvalidClientMetadata => "invalid_client_metadata",
		ArgumentKind::InvalidRedirectUri => "invalid_redirect_uri",
		ArgumentKind::InvalidSoftwareStatement => "invalid_software_statement",
		// Solo lo produce `key-management`; aquí no es alcanzable.
		ArgumentKind::InvalidKey => "invalid_client_metadata",
	}
}

fn json_error(status: StatusCode, code: &str, description: Option<&str>) -> Response {
	let mut body = json!({ "error": code });
	if let (Some(description), Value::Object(map)) = (description, &mut body) {
		map.insert("error_description".to_owned(), description.into());
	}
	(status, Json(body)).into_response()
}
