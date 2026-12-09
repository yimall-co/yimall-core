//! Handlers de publicación: JWKS y documentos de descubrimiento.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};

use super::error::ApiError;
use super::state::KeyHttpState;

/// `Cache-Control` del JWKS (FR-027, BR-012).
const JWKS_CACHE_CONTROL: &str = "max-age=3600";

/// `GET /jwks.json` → 200 con el JWKS y `Cache-Control: max-age=3600`.
pub(super) async fn jwks(State(state): State<KeyHttpState>) -> Result<Response, ApiError> {
	let jwks = state.jwks.handle().await?;
	let mut response = Json(jwks).into_response();
	response.headers_mut().insert(
		header::CACHE_CONTROL,
		HeaderValue::from_static(JWKS_CACHE_CONTROL),
	);
	Ok(response)
}

/// `GET /.well-known/openid-configuration` → 200, o 503 si un contexto
/// nunca entregó sus campos (FR-038).
pub(super) async fn openid_configuration(
	State(state): State<KeyHttpState>,
) -> Result<Response, ApiError> {
	let document = state.discovery.openid_configuration().await?;
	Ok(Json(document).into_response())
}

/// `GET /.well-known/ssf-configuration` → 200, o 503 si `audit-and-security`
/// nunca entregó sus metadatos (FR-041).
pub(super) async fn ssf_configuration(
	State(state): State<KeyHttpState>,
) -> Result<Response, ApiError> {
	let document = state.discovery.ssf_configuration().await?;
	Ok(Json(document).into_response())
}
