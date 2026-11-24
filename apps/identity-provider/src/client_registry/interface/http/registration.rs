//! Handlers de registro (RFC 7591) y de gestión por el cliente (RFC 7592).

use std::net::SocketAddr;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::error::{ApiError, Surface};
use super::request::{blocking, client_ip, registration_bearer};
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
	let handler = state.register.clone();
	let json = blocking(Surface::Registration, move || {
		handler
			.handle(RegisterClientCommand {
				body: &body,
				bearer_token: bearer.as_deref(),
				client_ip: ip,
			})
			.map(|info| info.to_json())
	})
	.await?;
	Ok((StatusCode::CREATED, Json(json)).into_response())
}

/// `GET /register/{client_id}` → 200.
pub(super) async fn read(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let bearer = registration_bearer(&headers);
	let handler = state.get_configuration.clone();
	let json = blocking(Surface::Registration, move || {
		handler
			.handle(GetClientConfigurationQuery {
				client_id: &client_id,
				bearer_token: bearer.as_deref(),
			})
			.map(|info| info.to_json())
	})
	.await?;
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
	let handler = state.update_configuration.clone();
	let json = blocking(Surface::Registration, move || {
		handler
			.handle(UpdateClientConfigurationCommand {
				client_id: &client_id,
				bearer_token: bearer.as_deref(),
				body: &body,
			})
			.map(|info| info.to_json())
	})
	.await?;
	Ok(Json(json).into_response())
}

/// `DELETE /register/{client_id}` → 204.
pub(super) async fn delete(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let bearer = registration_bearer(&headers);
	let handler = state.delete_registration.clone();
	blocking(Surface::Registration, move || {
		handler.handle(DeleteClientRegistrationCommand {
			client_id: &client_id,
			bearer_token: bearer.as_deref(),
		})
	})
	.await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}
