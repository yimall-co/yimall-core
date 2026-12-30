//! Handlers de la API de administración. Pasan el valor crudo de la cabecera
//! `Authorization` a los casos de uso, que autentican antes de cualquier
//! efecto (FR-070).

use axum::Json;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::error::ApiError;
use super::request::raw_authorization;
use super::state::AppState;
use super::views;
use crate::client_registry::application::queries::ClientSummary;
use crate::client_registry::application::{
	AdminClientCommand, AdminError, RevokeInitialAccessTokenCommand,
};

/// `POST /admin/initial-access-tokens` → 201.
pub(super) async fn issue_token(
	State(state): State<AppState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let issued = state
		.issue_initial_token
		.handle(authorization.as_deref())
		.await?;
	let json = json!({
		"id": issued.id().as_str(),
		"initial_access_token": issued.value().expose(),
		"expires_at": issued.expires_at().epoch_secs(),
	});
	Ok((StatusCode::CREATED, Json(json)).into_response())
}

/// `DELETE /admin/initial-access-tokens/{id}` → 204.
pub(super) async fn revoke_token(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let token_id = path_id(&state, authorization.as_deref(), path).await?;
	state
		.revoke_initial_token
		.handle(RevokeInitialAccessTokenCommand {
			authorization_header: authorization.as_deref(),
			token_id: &token_id,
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
	let clients = state.list_clients.handle(authorization.as_deref()).await?;
	let json = json!({ "clients": clients.iter().map(views::summary).collect::<Vec<_>>() });
	Ok(Json(json).into_response())
}

/// `GET /admin/clients/{client_id}` → 200.
pub(super) async fn client_detail(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let detail = state
		.get_client_detail
		.handle(admin_command(&authorization, &client_id))
		.await?;
	Ok(Json(views::detail(&detail)).into_response())
}

/// `GET /admin/audit-events` → 200 `{"audit_events": [...]}`.
pub(super) async fn audit_events(
	State(state): State<AppState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let events = state
		.list_audit_events
		.handle(authorization.as_deref())
		.await?;
	let json = json!({ "audit_events": events.iter().map(views::audit_event).collect::<Vec<_>>() });
	Ok(Json(json).into_response())
}

/// `POST /admin/clients/{client_id}/suspend` → 200 con el resumen.
pub(super) async fn suspend(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let result = state
		.suspend_client
		.handle(admin_command(&authorization, &client_id))
		.await;
	summary_response(result)
}

/// `POST /admin/clients/{client_id}/reactivate`.
pub(super) async fn reactivate(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let result = state
		.reactivate_client
		.handle(admin_command(&authorization, &client_id))
		.await;
	summary_response(result)
}

/// `POST /admin/clients/{client_id}/revoke`.
pub(super) async fn revoke(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let result = state
		.revoke_client
		.handle(admin_command(&authorization, &client_id))
		.await;
	summary_response(result)
}

/// `POST /admin/clients/{client_id}/promote`.
pub(super) async fn promote(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let result = state
		.promote_client
		.handle(admin_command(&authorization, &client_id))
		.await;
	summary_response(result)
}

/// `POST /admin/clients/{client_id}/demote`.
pub(super) async fn demote(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let result = state
		.demote_client
		.handle(admin_command(&authorization, &client_id))
		.await;
	summary_response(result)
}

/// `POST /admin/clients/{client_id}/rotate-secret` → 200 con el secreto nuevo
/// (se entrega una sola vez).
pub(super) async fn rotate_secret(
	State(state): State<AppState>,
	path: PathId,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let client_id = path_id(&state, authorization.as_deref(), path).await?;
	let rotated = state
		.rotate_secret
		.handle(admin_command(&authorization, &client_id))
		.await?;
	let json = json!({
		"client_id": rotated.client_id().as_str(),
		"client_secret": rotated.client_secret().expose(),
		"client_secret_expires_at": 0,
	});
	Ok(Json(json).into_response())
}

/// Identificador de la ruta, que puede venir ilegible.
type PathId = Result<Path<String>, PathRejection>;

/// Un identificador ilegible es una solicitud mal formada (BR-022), y solo se
/// le dice a un administrador (FR-070).
async fn path_id(
	state: &AppState,
	authorization: Option<&str>,
	path: PathId,
) -> Result<String, AdminError> {
	match path {
		Ok(Path(id)) => Ok(id),
		Err(_) => {
			state
				.admin_authenticator
				.authenticate(authorization)
				.await?;
			Err(AdminError::InvalidRequest)
		}
	}
}

/// Comando de administración armado con la cabecera cruda y el `client_id`
/// de la ruta.
fn admin_command<'a>(
	authorization: &'a Option<String>,
	client_id: &'a str,
) -> AdminClientCommand<'a> {
	AdminClientCommand {
		authorization_header: authorization.as_deref(),
		client_id,
	}
}

/// Respuesta de una acción de administración que devuelve el resumen del
/// cliente.
fn summary_response(result: Result<ClientSummary, AdminError>) -> Result<Response, ApiError> {
	let summary = result?;
	Ok(Json(views::summary(&summary)).into_response())
}
