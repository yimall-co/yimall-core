//! Único adaptador que traduce errores de dominio a HTTP (D-11).
//!
//! Ninguna respuesta incluye secretos, tokens ni detalles internos
//! (NFR-003): los fallos de autenticación llevan un cuerpo fijo y los de
//! almacenamiento un mensaje genérico.

use axum::Json;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::shared_kernel::{ArgumentKind, DomainError};

/// Superficie que responde: cambia la forma del 401.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
	/// `/register` y `/register/*` (RFC 7591/7592, RFC 6750).
	Registration,
	/// `/admin/*`.
	Admin,
}

/// Error de un handler.
#[derive(Debug)]
pub(super) enum ApiError {
	Domain {
		error: DomainError,
		surface: Surface,
	},
	/// No se pudo leer el cuerpo (demasiado grande o ilegible).
	Body { status: StatusCode },
}

impl ApiError {
	pub(super) fn domain(error: DomainError, surface: Surface) -> Self {
		Self::Domain { error, surface }
	}

	pub(super) fn body(rejection: &BytesRejection) -> Self {
		Self::Body {
			status: rejection.status(),
		}
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		match self {
			Self::Domain { error, surface } => domain_response(error, surface),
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

fn domain_response(error: DomainError, surface: Surface) -> Response {
	match error {
		DomainError::InvalidArgument { kind, detail } => {
			json_error(StatusCode::BAD_REQUEST, argument_code(kind), Some(&detail))
		}
		DomainError::Unauthenticated { .. } => match surface {
			Surface::Registration => {
				let mut response = json_error(StatusCode::UNAUTHORIZED, "invalid_token", None);
				response.headers_mut().insert(
					header::WWW_AUTHENTICATE,
					HeaderValue::from_static(r#"Bearer error="invalid_token""#),
				);
				response
			}
			Surface::Admin => {
				let mut response = json_error(StatusCode::UNAUTHORIZED, "unauthorized", None);
				response
					.headers_mut()
					.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
				response
			}
		},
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
		DomainError::Unavailable { detail } => {
			// El detalle es interno (p. ej. del almacenamiento): va al
			// registro de operación, nunca a la respuesta.
			eprintln!("error interno del servicio: {detail}");
			json_error(
				StatusCode::SERVICE_UNAVAILABLE,
				"temporarily_unavailable",
				Some("el servicio no puede atender la solicitud ahora; reintente más tarde"),
			)
		}
	}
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
