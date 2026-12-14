//! API de administración de cuentas: consulta de la auditoría (US-022,
//! decisión 14 del ODD). Autentica al administrador **antes** de validar los
//! filtros y de leer; la consulta queda auditada y, si no puede auditarse, no
//! devuelve datos (503).

use std::net::SocketAddr;

use axum::Json;
use axum::extract::{ConnectInfo, Query, State};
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
	AuditQueryError, QueriedAuditEvents, RawAuditFilters,
};
use crate::identity_and_accounts::domain::{AccountAuditEvent, RequestContext, SourceIp};

/// Ruta de la consulta de la auditoría de cuentas (decisión 14).
pub const AUDIT_EVENTS_PATH: &str = "/admin/accounts/audit-events";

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
