//! Handlers de la API de administración de claves (US-008, US-009, US-010).
//! Pasan el valor crudo de `Authorization` a los casos de uso, que autentican
//! antes de cualquier efecto (FR-036, FR-039).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::error::ApiError;
use super::state::KeyHttpState;
use super::views;

/// Valor crudo de `Authorization`; un valor que no es texto cuenta como
/// credencial inválida (cadena vacía).
fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// `GET /admin/keys` → 200 `{"keys": [...]}`.
pub(super) async fn list_keys(
	State(state): State<KeyHttpState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let keys = state.admin_queries.keys(authorization.as_deref()).await?;
	let json = json!({ "keys": keys.iter().map(views::key).collect::<Vec<_>>() });
	Ok(Json(json).into_response())
}

/// `GET /admin/key-events` → 200 `{"events": [...]}`.
pub(super) async fn list_events(
	State(state): State<KeyHttpState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let events = state.admin_queries.events(authorization.as_deref()).await?;
	let json = json!({ "events": events.iter().map(views::audit_event).collect::<Vec<_>>() });
	Ok(Json(json).into_response())
}

/// `POST /admin/keys/rotate/{alg}` → 201 `{"key": <la clave siguiente>}`.
pub(super) async fn rotate(
	State(state): State<KeyHttpState>,
	Path(algorithm): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let next = state
		.rotate
		.handle(authorization.as_deref(), &algorithm)
		.await?;
	Ok((StatusCode::CREATED, Json(views::single(&next))).into_response())
}

/// `POST /admin/keys/{kid}/revoke` → 200 con la clave revocada y, si los
/// hubo, la descartada y la de reposición.
pub(super) async fn revoke(
	State(state): State<KeyHttpState>,
	Path(kid): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let outcome = state.revoke.handle(authorization.as_deref(), &kid).await?;
	let json = views::revocation(
		&outcome.revoked,
		outcome.discarded.as_ref(),
		outcome.replacement.as_ref(),
	);
	Ok(Json(json).into_response())
}
