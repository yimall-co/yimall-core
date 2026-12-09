//! Handlers de registro (RFC 7591) y de gestión por el cliente (RFC 7592).

use std::net::SocketAddr;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::error::{ApiError, Surface};
use super::request::{api_error, client_ip, registration_bearer};
use super::state::AppState;
use crate::client_registry::application::{
	DeleteClientRegistrationCommand, GetClientConfigurationQuery, RegisterClientCommand,
	UpdateClientConfigurationCommand,
};

type Body = Result<Bytes, BytesRejection>;

/// `POST /register` → 201 con la información del cliente.
pub(super) async fn register(
	State(state): State<AppState>,
	ConnectInfo(addr): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	body: Body,
) -> Result<Response, ApiError> {
	let body = body.map_err(|rejection| ApiError::body(&rejection))?;
	let bearer = registration_bearer(&headers);
	let ip = client_ip(addr);
	let json = state
		.register
		.handle(RegisterClientCommand {
			body: &body,
			bearer_token: bearer.as_deref(),
			client_ip: ip,
		})
		.await
		.map(|info| info.to_json())
		.map_err(api_error(Surface::Registration))?;
	Ok((StatusCode::CREATED, Json(json)).into_response())
}

/// `GET /register/{client_id}` → 200.
pub(super) async fn read(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let bearer = registration_bearer(&headers);
	let json = state
		.get_configuration
		.handle(GetClientConfigurationQuery {
			client_id: &client_id,
			bearer_token: bearer.as_deref(),
		})
		.await
		.map(|info| info.to_json())
		.map_err(api_error(Surface::Registration))?;
	Ok(Json(json).into_response())
}

/// `PUT /register/{client_id}` → 200 con un registration access token nuevo.
pub(super) async fn update(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
	body: Body,
) -> Result<Response, ApiError> {
	let body = body.map_err(|rejection| ApiError::body(&rejection))?;
	let bearer = registration_bearer(&headers);
	let json = state
		.update_configuration
		.handle(UpdateClientConfigurationCommand {
			client_id: &client_id,
			bearer_token: bearer.as_deref(),
			body: &body,
		})
		.await
		.map(|info| info.to_json())
		.map_err(api_error(Surface::Registration))?;
	Ok(Json(json).into_response())
}

/// `DELETE /register/{client_id}` → 204.
pub(super) async fn delete(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let bearer = registration_bearer(&headers);
	state
		.delete_registration
		.handle(DeleteClientRegistrationCommand {
			client_id: &client_id,
			bearer_token: bearer.as_deref(),
		})
		.await
		.map_err(api_error(Surface::Registration))?;
	Ok(StatusCode::NO_CONTENT.into_response())
}
