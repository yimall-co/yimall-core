//! API of the administrator of the context: query of the audit trail (US-013:
//! FR-087, FR-088, BR-022, BR-028; decision 20 of the feature document). It
//! authenticates the administrator **before** validating the filters and
//! reading; the query is audited and, if it cannot be audited, no data is
//! returned (503). It is not a state-changing request of a browser (no cookie
//! is involved), so it takes a `Bearer` credential and no CSRF token.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::error::{json_error, unavailable};
use super::login::request_context;
use super::state::AuthnHttpState;
use crate::authentication::application::instant::format_rfc3339;
use crate::authentication::application::ports::{AUDIT_PAGE_SIZE, AdminAuthError};
use crate::authentication::application::{AuditQueryError, QueriedAuditEvents, RawAuditFilters};
use crate::authentication::domain::AuthnAuditEvent;

/// Route of the query of the audit trail (decision 20).
pub const AUDIT_EVENTS_PATH: &str = "/admin/authn/audit-events";

/// `WWW-Authenticate` of FR-102 (RFC 9470, section 3).
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

/// Raw value of `Authorization`; a value that is not text counts as an invalid
/// credential (empty string).
fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// Unvalidated filters: the first value of a repeated parameter; unknown
/// parameters are ignored.
fn raw_filters(pairs: Vec<(String, String)>) -> RawAuditFilters {
	let mut filters = RawAuditFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"type" => &mut filters.kind,
			"sub" => &mut filters.sub,
			"from" => &mut filters.from,
			"to" => &mut filters.to,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

fn challenge(mut response: Response, value: &'static str) -> Response {
	response
		.headers_mut()
		.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static(value));
	response
}

/// FR-088, FR-102: 401 `unauthenticated`, 401 `insufficient_user_authentication`,
/// 403 `forbidden` or 503 when the administrator could not be checked.
fn admin_auth_error_response(error: AdminAuthError) -> Response {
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
		AdminAuthError::Unavailable => unavailable(),
	}
}

/// `GET /admin/authn/audit-events` → 200
/// `{"events": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) async fn list_audit_events(
	State(state): State<AuthnHttpState>,
	parts: Parts,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Response {
	let Some(audit) = &state.audit_query else {
		// Closed by default: without the use case wired, nothing is served.
		return unavailable();
	};
	let authorization = raw_authorization(&parts.headers);
	// An unreadable query string is an invalid filter.
	let filters = match query {
		Ok(Query(pairs)) => raw_filters(pairs),
		Err(_) => RawAuditFilters {
			page: Some(String::new()),
			..RawAuditFilters::default()
		},
	};
	match audit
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
		Err(AuditQueryError::Unavailable(error)) => {
			eprintln!("authentication: the audit query failed: {error}");
			unavailable()
		}
	}
}

/// One event, with the fields of FR-086: type, `sub`, `client_id`, `sid`,
/// cause, IP, user agent and instant. Absent values go as `null`. Never a
/// password, code, secret, hash, token or cookie value (NFR-007): the event
/// has none to show.
fn event(event: &AuthnAuditEvent) -> Value {
	let mut out = Map::new();
	out.insert("type".into(), event.kind().as_str().into());
	out.insert("sub".into(), event.subject().map(|sub| sub.as_str()).into());
	out.insert("client_id".into(), event.client_id().into());
	out.insert("sid".into(), event.sid().map(|sid| sid.as_str()).into());
	out.insert("cause".into(), event.cause().into());
	out.insert("ip".into(), event.ip().map(|ip| ip.to_string()).into());
	out.insert(
		"user_agent".into(),
		event.user_agent().map(|ua| ua.as_str()).into(),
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

	// FR-088, FR-102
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
	fn only_the_known_filters_are_read_and_the_first_value_wins() {
		let filters = raw_filters(vec![
			("type".into(), "session_closed".into()),
			("type".into(), "login_succeeded".into()),
			("ip".into(), "203.0.113.7".into()),
			("page".into(), "2".into()),
		]);
		assert_eq!(filters.kind.as_deref(), Some("session_closed"));
		assert_eq!(filters.page.as_deref(), Some("2"));
		assert_eq!(filters.sub, None);
	}
}
