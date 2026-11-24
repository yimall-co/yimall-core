//! Handlers de la API de administración. Pasan el valor crudo de la cabecera
//! `Authorization` a los casos de uso, que autentican antes de cualquier
//! efecto (FR-070).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::error::{ApiError, Surface};
use super::request::{blocking, raw_authorization};
use super::state::AppState;
use super::views;
use crate::client_registry::application::queries::ClientSummary;
use crate::client_registry::application::{
	AdminClientCommand, DemoteClient, PromoteClient, ReactivateClient, RevokeClient,
	RevokeInitialAccessTokenCommand, RotateClientSecretByAdmin, RotatedClientSecret, SuspendClient,
};
use crate::shared_kernel::DomainError;

/// `POST /admin/initial-access-tokens` → 201.
pub(super) async fn issue_token(
	State(state): State<AppState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let handler = state.issue_initial_token.clone();
	let json = blocking(Surface::Admin, move || {
		handler.handle(authorization.as_deref()).map(|issued| {
			json!({
				"id": issued.id().as_str(),
				"initial_access_token": issued.value().expose(),
				"expires_at": issued.expires_at().epoch_secs(),
			})
		})
	})
	.await?;
	Ok((StatusCode::CREATED, Json(json)).into_response())
}

/// `DELETE /admin/initial-access-tokens/{id}` → 204.
pub(super) async fn revoke_token(
	State(state): State<AppState>,
	Path(token_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let handler = state.revoke_initial_token.clone();
	blocking(Surface::Admin, move || {
		handler.handle(RevokeInitialAccessTokenCommand {
			authorization_header: authorization.as_deref(),
			token_id: &token_id,
		})
	})
	.await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /admin/clients` → 200 `{"clients": [...]}`.
pub(super) async fn list_clients(
	State(state): State<AppState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let handler = state.list_clients.clone();
	let json = blocking(Surface::Admin, move || {
		handler.handle(authorization.as_deref()).map(
			|clients| json!({ "clients": clients.iter().map(views::summary).collect::<Vec<_>>() }),
		)
	})
	.await?;
	Ok(Json(json).into_response())
}

/// `GET /admin/clients/{client_id}` → 200.
pub(super) async fn client_detail(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let json = run_on_client(
		state.get_client_detail.clone(),
		&headers,
		client_id,
		|handler, command| handler.handle(command).map(|detail| views::detail(&detail)),
	)
	.await?;
	Ok(Json(json).into_response())
}

/// `GET /admin/audit-events` → 200 `{"audit_events": [...]}`.
pub(super) async fn audit_events(
	State(state): State<AppState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let handler = state.list_audit_events.clone();
	let json = blocking(Surface::Admin, move || {
		handler.handle(authorization.as_deref()).map(
			|events| json!({ "audit_events": events.iter().map(views::audit_event).collect::<Vec<_>>() }),
		)
	})
	.await?;
	Ok(Json(json).into_response())
}

/// `POST /admin/clients/{client_id}/suspend` → 200 con el resumen.
pub(super) async fn suspend(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	summary_action::<SuspendClient>(state.suspend_client.clone(), &headers, client_id, |h, c| {
		h.handle(c)
	})
	.await
}

/// `POST /admin/clients/{client_id}/reactivate`.
pub(super) async fn reactivate(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	summary_action::<ReactivateClient>(
		state.reactivate_client.clone(),
		&headers,
		client_id,
		|h, c| h.handle(c),
	)
	.await
}

/// `POST /admin/clients/{client_id}/revoke`.
pub(super) async fn revoke(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	summary_action::<RevokeClient>(state.revoke_client.clone(), &headers, client_id, |h, c| {
		h.handle(c)
	})
	.await
}

/// `POST /admin/clients/{client_id}/promote`.
pub(super) async fn promote(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	summary_action::<PromoteClient>(state.promote_client.clone(), &headers, client_id, |h, c| {
		h.handle(c)
	})
	.await
}

/// `POST /admin/clients/{client_id}/demote`.
pub(super) async fn demote(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	summary_action::<DemoteClient>(state.demote_client.clone(), &headers, client_id, |h, c| {
		h.handle(c)
	})
	.await
}

/// `POST /admin/clients/{client_id}/rotate-secret` → 200 con el secreto nuevo
/// (se entrega una sola vez).
pub(super) async fn rotate_secret(
	State(state): State<AppState>,
	Path(client_id): Path<String>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let json = run_on_client(
		state.rotate_secret.clone(),
		&headers,
		client_id,
		|handler: &RotateClientSecretByAdmin, command| {
			handler.handle(command).map(|rotated: RotatedClientSecret| {
				json!({
					"client_id": rotated.client_id().as_str(),
					"client_secret": rotated.client_secret().expose(),
					"client_secret_expires_at": 0,
				})
			})
		},
	)
	.await?;
	Ok(Json(json).into_response())
}

/// Acción de administración que devuelve el resumen del cliente.
async fn summary_action<H>(
	handler: Arc<H>,
	headers: &HeaderMap,
	client_id: String,
	run: fn(&H, AdminClientCommand<'_>) -> Result<ClientSummary, DomainError>,
) -> Result<Response, ApiError>
where
	H: Send + Sync + 'static,
{
	let json = run_on_client(handler, headers, client_id, move |handler, command| {
		run(handler, command).map(|summary| views::summary(&summary))
	})
	.await?;
	Ok(Json(json).into_response())
}

/// Ejecuta `run` sobre `handler` con el comando de administración armado con
/// la cabecera cruda y el `client_id` de la ruta.
async fn run_on_client<H>(
	handler: Arc<H>,
	headers: &HeaderMap,
	client_id: String,
	run: impl FnOnce(&H, AdminClientCommand<'_>) -> Result<Value, DomainError> + Send + 'static,
) -> Result<Value, ApiError>
where
	H: Send + Sync + 'static,
{
	let authorization = raw_authorization(headers);
	blocking(Surface::Admin, move || {
		run(
			&handler,
			AdminClientCommand {
				authorization_header: authorization.as_deref(),
				client_id: &client_id,
			},
		)
	})
	.await
}
