//! Handlers de la API de streams del cliente receptor (US-012). Pasan el
//! valor crudo de `Authorization` y el cuerpo sin interpretar al caso de uso,
//! que autentica antes de cualquier efecto o validación (FR-037): un cuerpo
//! mal formado de alguien sin credencial es 401, no 400.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::error::StreamApiError;
use super::state::AuditHttpState;
use super::views;

fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// `POST /ssf/stream` → 201 con la configuración (FR-038); 409 si ya existe
/// (FR-039).
pub(super) async fn create_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state
		.manage_stream
		.create(authorization.as_deref(), &body)
		.await?;
	Ok((
		StatusCode::CREATED,
		Json(views::stream(&stream, state.transmitter.as_deref(), false)),
	)
		.into_response())
}

/// `GET /ssf/stream` → 200 con la configuración, o 404 `not_found` (FR-040).
pub(super) async fn read_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state.manage_stream.read(authorization.as_deref()).await?;
	Ok(Json(views::stream(&stream, state.transmitter.as_deref(), false)).into_response())
}

/// `PATCH` y `PUT /ssf/stream` → 200 con la configuración nueva (FR-041).
/// Ambos conservan lo no enviado.
pub(super) async fn update_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state
		.manage_stream
		.update(authorization.as_deref(), &body)
		.await?;
	Ok(Json(views::stream(&stream, state.transmitter.as_deref(), false)).into_response())
}

/// `DELETE /ssf/stream` → 204 (FR-042).
pub(super) async fn delete_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	state.manage_stream.delete(authorization.as_deref()).await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /ssf/status` → 200 `{"stream_id", "status"}` (FR-043).
pub(super) async fn read_status(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state.manage_stream.read(authorization.as_deref()).await?;
	Ok(Json(views::status(stream.client_id().as_str(), stream.status())).into_response())
}

/// `POST /ssf/status` `{"status": "enabled|paused|disabled"}` → 200
/// `{"stream_id", "status"}` (FR-044); 403 si el administrador lo deshabilitó
/// (FR-071).
pub(super) async fn update_status(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state
		.manage_stream
		.set_status(authorization.as_deref(), &body)
		.await?;
	Ok(Json(views::status(stream.client_id().as_str(), stream.status())).into_response())
}

/// `POST /ssf/verify` `{"state": "..."}` → 204 (FR-045).
pub(super) async fn verify_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	state
		.manage_stream
		.verify(authorization.as_deref(), &body)
		.await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /ssf/poll` (RFC 8936) → 200 `{"sets": {jti: jws}, "moreAvailable"}`
/// (FR-061). Autentica antes de leer el cuerpo (FR-037).
pub(super) async fn poll_sets(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, StreamApiError> {
	let authorization = raw_authorization(&headers);
	let outcome = state
		.poll_sets
		.poll(authorization.as_deref(), &body)
		.await?;
	Ok(Json(views::poll(&outcome)).into_response())
}
