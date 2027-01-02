//! API de administración de cuentas: el rol `admin` (US-018) y la consulta de
//! la auditoría (US-022, decisión 14 del ODD). Autentica al administrador **antes** de validar los
//! filtros y de leer; la consulta queda auditada y, si no puede auditarse, no
//! devuelve datos (503).

use std::net::SocketAddr;

use axum::Json;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::error::{admin_auth_error_response, internal_error_response, json_error};
use super::state::IdentityHttpState;
use super::user_agent_of;
use crate::identity_and_accounts::application::instant::format_rfc3339;
use crate::identity_and_accounts::application::ports::AUDIT_PAGE_SIZE;
use crate::identity_and_accounts::application::{
	AccountAdministrationError, AccountLifecycle, AdminRoleChange, AuditQueryError,
	LifecycleAction, QueriedAuditEvents, RawAuditFilters,
};
use crate::identity_and_accounts::domain::{AccountAuditEvent, RequestContext, SourceIp};

/// Ruta de la consulta de la auditoría de cuentas (decisión 14).
pub const AUDIT_EVENTS_PATH: &str = "/admin/accounts/audit-events";

/// Ruta del rol `admin` de una cuenta (US-018).
pub const ADMIN_ROLE_PATH: &str = "/admin/accounts/{sub}/admin-role";

/// Una cuenta (US-021).
pub const ACCOUNT_PATH: &str = "/admin/accounts/{sub}";
pub const DEACTIVATE_PATH: &str = "/admin/accounts/{sub}/deactivate";
pub const REACTIVATE_PATH: &str = "/admin/accounts/{sub}/reactivate";
pub const CANCEL_DELETION_PATH: &str = "/admin/accounts/{sub}/cancel-deletion";

/// Valor crudo de `Authorization`; un valor que no es texto cuenta como
/// credencial inválida (cadena vacía).
fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// Filtros sin validar: primer valor de un parámetro repetido; los
/// desconocidos se ignoran.
fn raw_filters(pairs: Vec<(String, String)>) -> RawAuditFilters {
	let mut filters = RawAuditFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"type" => &mut filters.kind,
			"sub" => &mut filters.sub,
			"ip" => &mut filters.ip,
			"from" => &mut filters.from,
			"to" => &mut filters.to,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

/// IP del socket y navegador saneado (FR-074); sin `ConnectInfo`, solo el
/// navegador.
fn request_context(parts: &Parts) -> RequestContext {
	let mut context = RequestContext::none();
	if let Some(ConnectInfo(addr)) = parts.extensions.get::<ConnectInfo<SocketAddr>>().copied() {
		context = context.with_ip(SourceIp::from_socket(addr));
	}
	match user_agent_of(&parts.headers) {
		Some(raw) => context.with_user_agent(&raw),
		None => context,
	}
}

/// `GET /admin/accounts/audit-events` → 200
/// `{"events": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) async fn list_audit_events(
	State(state): State<IdentityHttpState>,
	parts: Parts,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Response {
	let authorization = raw_authorization(&parts.headers);
	// Una cadena de consulta ilegible equivale a un filtro inválido.
	let filters = match query {
		Ok(Query(pairs)) => raw_filters(pairs),
		Err(_) => RawAuditFilters {
			page: Some(String::new()),
			..RawAuditFilters::default()
		},
	};
	match state
		.query_audit_events
		.execute(authorization.as_deref(), &filters, &request_context(&parts))
		.await
	{
		Ok(queried) => Json(page(&queried)).into_response(),
		Err(AuditQueryError::Authentication(error)) => admin_auth_error_response(error),
		Err(AuditQueryError::InvalidFilter(invalid)) => json_error(
			StatusCode::BAD_REQUEST,
			"invalid_request",
			&format!(
				"el parámetro «{}» tiene un formato inválido",
				invalid.parameter
			),
		),
		Err(AuditQueryError::Unavailable(error)) => internal_error_response(&error.to_string()),
	}
}

/// `PUT /admin/accounts/{sub}/admin-role` → 204 (FR-066).
pub(super) async fn grant_admin_role(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_admin_role(&state, &sub, AdminRoleChange::Grant, &parts).await
}

/// `DELETE /admin/accounts/{sub}/admin-role` → 204 (FR-066).
pub(super) async fn revoke_admin_role(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_admin_role(&state, &sub, AdminRoleChange::Revoke, &parts).await
}

async fn change_admin_role(
	state: &IdentityHttpState,
	sub: &str,
	change: AdminRoleChange,
	parts: &Parts,
) -> Response {
	let authorization = raw_authorization(&parts.headers);
	let outcome = state
		.manage_admin_role
		.execute(
			authorization.as_deref(),
			sub,
			change,
			&request_context(parts),
		)
		.await;
	match outcome {
		Ok(()) => StatusCode::NO_CONTENT.into_response(),
		Err(error) => administration_error_response(&error),
	}
}

/// `POST /admin/accounts/{sub}/deactivate` → 200 (FR-075).
pub(super) async fn deactivate(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_lifecycle(&state, &sub, LifecycleAction::Deactivate, &parts).await
}

/// `POST /admin/accounts/{sub}/reactivate` → 200 (FR-076).
pub(super) async fn reactivate(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_lifecycle(&state, &sub, LifecycleAction::Reactivate, &parts).await
}

/// `DELETE /admin/accounts/{sub}` → 200 (FR-077, FR-094).
pub(super) async fn delete_account(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_lifecycle(&state, &sub, LifecycleAction::Delete, &parts).await
}

/// `POST /admin/accounts/{sub}/cancel-deletion` → 200 (FR-078).
pub(super) async fn cancel_deletion(
	State(state): State<IdentityHttpState>,
	Path(sub): Path<String>,
	parts: Parts,
) -> Response {
	change_lifecycle(&state, &sub, LifecycleAction::CancelDeletion, &parts).await
}

/// 200 `{"sub", "state", "deletion_due_at"}`.
async fn change_lifecycle(
	state: &IdentityHttpState,
	sub: &str,
	action: LifecycleAction,
	parts: &Parts,
) -> Response {
	let authorization = raw_authorization(&parts.headers);
	let outcome = state
		.manage_account_lifecycle
		.execute(
			authorization.as_deref(),
			sub,
			action,
			&request_context(parts),
		)
		.await;
	match outcome {
		Ok(AccountLifecycle {
			sub,
			state,
			deletion_due_at,
		}) => Json(json!({
			"sub": sub.as_str(),
			"state": state.as_str(),
			"deletion_due_at": deletion_due_at.map(|at| at.epoch_secs()),
		}))
		.into_response(),
		Err(error) => administration_error_response(&error),
	}
}

/// BR-030.
fn administration_error_response(error: &AccountAdministrationError) -> Response {
	use AccountAdministrationError as Refused;
	let (status, code) = match error {
		Refused::Authentication(error) => return admin_auth_error_response(*error),
		Refused::Unavailable(error) => return internal_error_response(&error.to_string()),
		Refused::InvalidAccount => (StatusCode::BAD_REQUEST, "invalid_request"),
		Refused::NotFound => (StatusCode::NOT_FOUND, "not_found"),
		Refused::InvalidTransition => (StatusCode::CONFLICT, "invalid_state_transition"),
		Refused::OwnAccount | Refused::LastAdministrator => (StatusCode::CONFLICT, "conflict"),
	};
	json_error(status, code, &error.to_string())
}

/// Un evento: tipo, `sub` afectado, quien actúa, IP, navegador e instante
/// (FR-074). La IP y el navegador ausentes van como `null` y marcados
/// (`ip_absent`, `user_agent_absent`; FR-105). Nunca perfil ni credenciales.
fn event(event: &AccountAuditEvent) -> Value {
	let mut out = Map::new();
	out.insert("type".into(), event.kind().as_str().into());
	out.insert("sub".into(), event.subject().map(|sub| sub.as_str()).into());
	out.insert(
		"actor".into(),
		json!({"type": event.actor().kind_name(), "id": event.actor().value()}),
	);
	out.insert("ip".into(), event.ip().map(|ip| ip.to_string()).into());
	out.insert("ip_absent".into(), event.ip().is_none().into());
	out.insert(
		"user_agent".into(),
		event.user_agent().map(|ua| ua.as_str()).into(),
	);
	out.insert(
		"user_agent_absent".into(),
		event.user_agent().is_none().into(),
	);
	out.insert(
		"occurred_at".into(),
		event.occurred_at().epoch_secs().into(),
	);
	out.insert(
		"occurred_at_iso".into(),
		format_rfc3339(event.occurred_at()).into(),
	);
	Value::Object(out)
}

fn page(queried: &QueriedAuditEvents) -> Value {
	json!({
		"events": queried.result.events.iter().map(event).collect::<Vec<_>>(),
		"page": queried.page,
		"page_size": AUDIT_PAGE_SIZE,
		"has_more": queried.result.has_more,
	})
}
