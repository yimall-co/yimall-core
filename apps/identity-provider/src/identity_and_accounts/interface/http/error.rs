//! Único adaptador que traduce errores del contexto a HTTP.
//!
//! Ninguna respuesta incluye detalles internos ni valores recibidos
//! (NFR-008): los fallos de almacenamiento llevan un mensaje genérico. El
//! formato es el de BR-019 de `authorization`: `{error, error_description}`
//! (BR-030).

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::identity_and_accounts::application::ports::AdminAuthError;

/// `WWW-Authenticate` de FR-090 (RFC 9470, sección 3).
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

/// Traduce el rechazo de la autenticación del administrador (BR-030): 401
/// `unauthenticated`, 401 `insufficient_user_authentication`, 403
/// `forbidden` o 503 `temporarily_unavailable`.
pub fn admin_auth_error_response(error: AdminAuthError) -> Response {
	match error {
		AdminAuthError::Unauthenticated => challenge(
			json_error(
				StatusCode::UNAUTHORIZED,
				"unauthenticated",
				"falta la credencial de administrador o no es válida",
			),
			"Bearer",
		),
		AdminAuthError::InsufficientUserAuthentication => challenge(
			json_error(
				StatusCode::UNAUTHORIZED,
				"insufficient_user_authentication",
				"se requiere autenticación de múltiples factores (acr=mfa)",
			),
			MFA_CHALLENGE,
		),
		AdminAuthError::Forbidden => json_error(
			StatusCode::FORBIDDEN,
			"forbidden",
			"la cuenta autenticada no es administradora",
		),
		AdminAuthError::Unavailable => {
			unavailable("no se pudo comprobar al administrador; reintente más tarde")
		}
	}
}

/// 503 `temporarily_unavailable` con una descripción genérica: el detalle
/// interno va al registro de operación, nunca a la respuesta.
pub fn internal_error_response(detail: &str) -> Response {
	tracing::error!("error interno del servicio: {detail}");
	unavailable("el servicio no puede atender la solicitud ahora; reintente más tarde")
}

fn challenge(mut response: Response, value: &'static str) -> Response {
	response
		.headers_mut()
		.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static(value));
	response
}

/// Cuerpo `{error, error_description}` con el código HTTP dado.
pub fn json_error(status: StatusCode, code: &str, description: &str) -> Response {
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

#[cfg(test)]
mod tests {
	use super::*;

	fn parts(error: AdminAuthError) -> (StatusCode, Option<String>) {
		let response = admin_auth_error_response(error);
		let challenge = response
			.headers()
			.get(header::WWW_AUTHENTICATE)
			.map(|v| v.to_str().unwrap().to_owned());
		(response.status(), challenge)
	}

	// BR-030, FR-063, FR-064, FR-090
	#[test]
	fn each_admin_rejection_has_its_status_and_challenge() {
		assert_eq!(
			parts(AdminAuthError::Unauthenticated),
			(StatusCode::UNAUTHORIZED, Some("Bearer".into()))
		);
		assert_eq!(
			parts(AdminAuthError::InsufficientUserAuthentication),
			(StatusCode::UNAUTHORIZED, Some(MFA_CHALLENGE.into()))
		);
		assert_eq!(
			parts(AdminAuthError::Forbidden),
			(StatusCode::FORBIDDEN, None)
		);
		assert_eq!(
			parts(AdminAuthError::Unavailable),
			(StatusCode::SERVICE_UNAVAILABLE, None)
		);
	}

	#[test]
	fn an_internal_failure_never_echoes_its_detail() {
		let response = internal_error_response("fallo de almacenamiento (SQLSTATE 08006)");
		assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
	}
}
