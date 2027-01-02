//! The APIs of the user (US-008) and of the administrator (US-009, US-011).
//! The handlers hand the raw input to the use cases, which authenticate before
//! they validate. The credential is a `Bearer` token, never a cookie, so there
//! is no CSRF to protect from.

use axum::Json;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, RawQuery, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use url::form_urlencoded;

use super::request::{authorization, context};
use super::state::ConsentHttpState;
use crate::consent_and_grants::application::instant::format_rfc3339;
use crate::consent_and_grants::application::ports::PAGE_SIZE;
use crate::consent_and_grants::application::{
	ApiError, GrantView, GrantsPage, RawAuditFilter, RawGrantFilter,
};
use crate::consent_and_grants::domain::{Actor, AuditEvent, ClaimName, Permissions, Scope};

/// RFC 9470, section 3.
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

/// `GET /consent/grants?page=n` → 200
/// `{"grants": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) async fn list_own(
	State(state): State<ConsentHttpState>,
	RawQuery(query): RawQuery,
	parts: Parts,
) -> Response {
	let [page] = parameters(query.as_deref(), ["page"]);
	match state
		.user
		.list(authorization(&parts.headers), page.as_deref())
		.await
	{
		Ok(found) => Json(grants(&found, false)).into_response(),
		Err(error) => refused(error),
	}
}

/// `DELETE /consent/grants/{client_id}` → 204.
pub(super) async fn revoke_own(
	State(state): State<ConsentHttpState>,
	client_id: Result<Path<String>, PathRejection>,
	parts: Parts,
) -> Response {
	// One that cannot be read has no grant: the use case answers it.
	let client_id = client_id.map(|Path(id)| id).unwrap_or_default();
	no_content(
		state
			.user
			.revoke(authorization(&parts.headers), &client_id, &context(&parts))
			.await,
	)
}

/// `GET /admin/consent/grants?sub=…&client_id=…&page=n` → 200, as the one of
/// the user with the `sub` of each grant.
pub(super) async fn list_any(
	State(state): State<ConsentHttpState>,
	RawQuery(query): RawQuery,
	parts: Parts,
) -> Response {
	let [sub, client_id, page] = parameters(query.as_deref(), ["sub", "client_id", "page"]);
	let filter = RawGrantFilter {
		sub,
		client_id,
		page,
	};
	match state
		.admin
		.list(authorization(&parts.headers), &filter, &context(&parts))
		.await
	{
		Ok(found) => Json(grants(&found, true)).into_response(),
		Err(error) => refused(error),
	}
}

/// `DELETE /admin/consent/grants/{sub}/{client_id}` → 204.
pub(super) async fn revoke_any(
	State(state): State<ConsentHttpState>,
	pair: Result<Path<(String, String)>, PathRejection>,
	parts: Parts,
) -> Response {
	let (sub, client_id) = pair.map(|Path(pair)| pair).unwrap_or_default();
	no_content(
		state
			.admin
			.revoke(
				authorization(&parts.headers),
				(&sub, &client_id),
				&context(&parts),
			)
			.await,
	)
}

/// `GET /admin/consent/audit-events?type=…&sub=…&from=…&to=…&page=n` → 200
/// `{"events": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) async fn audit_events(
	State(state): State<ConsentHttpState>,
	RawQuery(query): RawQuery,
	parts: Parts,
) -> Response {
	let [kind, sub, from, to, page] =
		parameters(query.as_deref(), ["type", "sub", "from", "to", "page"]);
	let filter = RawAuditFilter {
		kind,
		sub,
		from,
		to,
		page,
	};
	match state
		.admin
		.audit_events(authorization(&parts.headers), &filter, &context(&parts))
		.await
	{
		Ok(found) => Json(json!({
			"events": found.events.iter().map(event).collect::<Vec<_>>(),
			"page": found.page,
			"page_size": PAGE_SIZE,
			"has_more": found.has_more,
		}))
		.into_response(),
		Err(error) => refused(error),
	}
}

/// The known parameters; the others are ignored. A repeated one becomes empty,
/// which none of them accepts.
fn parameters<const N: usize>(query: Option<&str>, names: [&str; N]) -> [Option<String>; N] {
	let mut found = [const { None }; N];
	for (name, value) in form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
		if let Some(index) = names.iter().position(|known| *known == name) {
			found[index] = Some(match found[index] {
				None => value.into_owned(),
				Some(_) => String::new(),
			});
		}
	}
	found
}

fn names(permissions: &Permissions) -> (Vec<&str>, Vec<&str>) {
	(
		permissions.scopes().iter().map(Scope::as_str).collect(),
		permissions.claims().iter().map(ClaimName::as_str).collect(),
	)
}

fn grants(found: &GrantsPage, with_sub: bool) -> Value {
	let grant = |view: &GrantView| {
		let grant = &view.grant;
		let (scopes, claims) = names(grant.permissions());
		let mut out = json!({
			"client_id": grant.key().client_id.as_str(),
			"client_name": view.client_name,
			"logo_uri": view.logo_uri,
			"scopes": scopes,
			"claims": claims,
			"first_granted_at": grant.first_granted_at().epoch_secs(),
			"last_extended_at": grant.last_extended_at().epoch_secs(),
		});
		if with_sub {
			out["sub"] = grant.key().sub.as_str().into();
		}
		out
	};
	json!({
		"grants": found.grants.iter().map(grant).collect::<Vec<_>>(),
		"page": found.page,
		"page_size": PAGE_SIZE,
		"has_more": found.has_more,
	})
}

/// FR-048. An absent value is `null`.
fn event(event: &AuditEvent) -> Value {
	let data = event.data();
	let (scopes, claims) = names(&data.permissions);
	let (actor, id) = match &data.actor {
		Actor::User(sub) => ("user", Some(sub.as_str())),
		Actor::Administrator(sub) => ("administrator", Some(sub.as_str())),
		Actor::ClientRegistry => ("client-registry", None),
		Actor::IdentityAndAccounts => ("identity-and-accounts", None),
	};
	json!({
		"type": data.kind.as_str(),
		"sub": data.sub.as_ref().map(|sub| sub.as_str()),
		"client_id": data.client_id.as_ref().map(|id| id.as_str()),
		"scopes": scopes,
		"claims": claims,
		"cause": data.cause.map(|cause| cause.as_str()),
		"actor": {"type": actor, "id": id},
		"ip": data.context.ip.map(|ip| ip.to_string()),
		"user_agent": data.context.user_agent.as_ref().map(|agent| agent.as_str()),
		"occurred_at": data.occurred_at.epoch_secs(),
		"occurred_at_iso": format_rfc3339(data.occurred_at),
	})
}

fn no_content(result: Result<(), ApiError>) -> Response {
	match result {
		Ok(()) => StatusCode::NO_CONTENT.into_response(),
		Err(error) => refused(error),
	}
}

fn refused(error: ApiError) -> Response {
	let (status, code, description, challenge) = match error {
		ApiError::Unauthenticated => (
			StatusCode::UNAUTHORIZED,
			"unauthenticated",
			"an active access token of an active account is required".to_owned(),
			Some("Bearer"),
		),
		ApiError::MfaRequired => (
			StatusCode::UNAUTHORIZED,
			"insufficient_user_authentication",
			"multi-factor authentication is required".to_owned(),
			Some(MFA_CHALLENGE),
		),
		ApiError::Forbidden => (
			StatusCode::FORBIDDEN,
			"forbidden",
			"the account is not an administrator".to_owned(),
			None,
		),
		ApiError::NotFirstParty => (
			StatusCode::FORBIDDEN,
			"forbidden",
			"the token was not issued to a first party client".to_owned(),
			None,
		),
		ApiError::InvalidRequest(parameter) => (
			StatusCode::BAD_REQUEST,
			"invalid_request",
			format!("missing or malformed parameter: {parameter}"),
			None,
		),
		ApiError::NotFound => (
			StatusCode::NOT_FOUND,
			"not_found",
			"the grant does not exist".to_owned(),
			None,
		),
		ApiError::Unavailable => (
			StatusCode::SERVICE_UNAVAILABLE,
			"temporarily_unavailable",
			"the service is temporarily unavailable".to_owned(),
			None,
		),
	};
	let body = Json(json!({"error": code, "error_description": description}));
	let mut response = (status, body).into_response();
	if let Some(challenge) = challenge {
		response.headers_mut().insert(
			header::WWW_AUTHENTICATE,
			HeaderValue::from_static(challenge),
		);
	}
	response
}
