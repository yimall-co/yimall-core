//! `GET /admin/tokens` and `POST /admin/tokens/revoke` (US-020). The handlers
//! hand the raw input to the use case, which authenticates before it validates
//! (FR-114).

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, RawQuery, State};
use axum::http::{Extensions, HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use serde_json::{Map, Value, json};
use url::form_urlencoded;

use super::client_request::{error_body, no_cache, unavailable};
use super::security_headers::apply_common_headers;
use crate::authorization::application::ports::TokenSummary;
use crate::authorization::application::{
	AdminError, AdminPage, AdminRequest, RawTokenFilter, TokenAdministration,
};
use crate::authorization::domain::{AuditContext, TokenKind};

pub const ADMIN_TOKENS_PATH: &str = "/admin/tokens";
pub const ADMIN_TOKENS_REVOKE_PATH: &str = "/admin/tokens/revoke";

/// Far above a `client_id` or a `sub`.
const MAX_BODY_BYTES: usize = 4 * 1024;

/// RFC 9470, section 3.
const MFA_CHALLENGE: &str = r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#;

#[derive(Clone)]
pub struct AdminTokensHttpState {
	pub administration: Arc<TokenAdministration>,
}

impl AdminTokensHttpState {
	pub fn new(administration: Arc<TokenAdministration>) -> Self {
		Self { administration }
	}
}

/// The router of the API, to merge into the application.
pub fn build_admin_tokens_router(state: AdminTokensHttpState) -> Router {
	Router::new()
		.route(ADMIN_TOKENS_PATH, get(list))
		.route(ADMIN_TOKENS_REVOKE_PATH, post(revoke))
		.layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
		.layer(middleware::map_response(no_cache))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

/// `POST /admin/tokens/revoke` with `{"client_id": …}` or `{"sub": …}` →
/// 200 `{"revoked": n}`.
async fn revoke(
	State(state): State<AdminTokensHttpState>,
	headers: HeaderMap,
	extensions: Extensions,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let is_json = headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
	let filter = body
		.ok()
		.filter(|_| is_json)
		.and_then(|body| body_filter(&body));
	let request = request(&headers, &extensions, filter);
	match state.administration.revoke(request).await {
		Ok(revoked) => Json(json!({"revoked": revoked})).into_response(),
		Err(error) => refused(error),
	}
}

/// `GET /admin/tokens?client_id=…|sub=…&page=…` → 200
/// `{"tokens": [...], "page": n, "next_page": n | null}`.
async fn list(
	State(state): State<AdminTokensHttpState>,
	headers: HeaderMap,
	extensions: Extensions,
	RawQuery(query): RawQuery,
) -> Response {
	let mut parameters = BTreeMap::new();
	let mut well_formed = true;
	for (name, value) in form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
		let known = matches!(&*name, "client_id" | "sub" | "page");
		let repeated = parameters
			.insert(name.into_owned(), value.into_owned())
			.is_some();
		well_formed &= known && !repeated;
	}
	let filter = well_formed.then(|| RawTokenFilter {
		client_id: parameters.remove("client_id"),
		sub: parameters.remove("sub"),
	});
	let request = request(&headers, &extensions, filter);
	let page = parameters.remove("page");
	match state.administration.active_tokens(request, page).await {
		Ok(found) => Json(view(&found)).into_response(),
		Err(error) => refused(error),
	}
}

/// More than one `Authorization` header authenticates nobody.
fn request(
	headers: &HeaderMap,
	extensions: &Extensions,
	filter: Option<RawTokenFilter>,
) -> AdminRequest {
	let mut values = headers.get_all(header::AUTHORIZATION).iter();
	let authorization = match (values.next(), values.next()) {
		(Some(only), None) => only.to_str().ok().map(str::to_owned),
		_ => None,
	};
	AdminRequest {
		authorization,
		filter,
		context: AuditContext {
			ip: extensions
				.get::<ConnectInfo<SocketAddr>>()
				.map(|ConnectInfo(address)| address.ip().to_canonical()),
			correlation_id: None,
		},
	}
}

/// The body of a revocation: an object with one member, `client_id` or `sub`,
/// with a text. `None` for anything else.
fn body_filter(body: &[u8]) -> Option<RawTokenFilter> {
	let parsed: Map<String, Value> = serde_json::from_slice(body).ok()?;
	// The parser keeps the last of a repeated member: the quotes of the text
	// tell that one member, and no other, was written.
	if parsed.len() != 1 || delimiting_quotes(body) != 4 {
		return None;
	}
	let (name, value) = parsed.into_iter().next()?;
	let Value::String(value) = value else {
		return None;
	};
	match name.as_str() {
		"client_id" => Some(RawTokenFilter {
			client_id: Some(value),
			sub: None,
		}),
		"sub" => Some(RawTokenFilter {
			client_id: None,
			sub: Some(value),
		}),
		_ => None,
	}
}

/// The quotes of valid JSON that open or close a string.
fn delimiting_quotes(json: &[u8]) -> usize {
	let mut escaped = false;
	json.iter()
		.filter(|&&byte| {
			let quote = byte == b'"' && !escaped;
			escaped = byte == b'\\' && !escaped;
			quote
		})
		.count()
}

/// FR-112: never the value of a token nor its hash.
fn view(found: &AdminPage) -> Value {
	let token = |token: &TokenSummary| {
		let kind = match token.kind {
			TokenKind::Access => "access_token",
			TokenKind::Id => "id_token",
			TokenKind::Refresh => "refresh_token",
		};
		json!({
			"id": token.identifier,
			"type": kind,
			"client_id": token.client_id.as_str(),
			"sub": token.sub,
			"scope": token.scopes.to_string(),
			"aud": token.audience,
			"issued_at": token.issued_at.epoch_secs(),
			"expires_at": token.expires_at.epoch_secs(),
		})
	};
	json!({
		"tokens": found.items.iter().map(token).collect::<Vec<_>>(),
		"page": found.page,
		"next_page": found.next_page,
	})
}

/// BR-019, with fixed descriptions.
fn refused(error: AdminError) -> Response {
	let (status, code, description, challenge) = match error {
		AdminError::Unauthenticated => (
			StatusCode::UNAUTHORIZED,
			"unauthenticated",
			"an access token of an administrator is required",
			Some("Bearer"),
		),
		AdminError::MfaRequired => (
			StatusCode::UNAUTHORIZED,
			"insufficient_user_authentication",
			"multi-factor authentication is required",
			Some(MFA_CHALLENGE),
		),
		AdminError::Forbidden => (
			StatusCode::FORBIDDEN,
			"forbidden",
			"the account is not an administrator",
			None,
		),
		AdminError::InvalidRequest => (
			StatusCode::BAD_REQUEST,
			"invalid_request",
			"the request is malformed",
			None,
		),
		AdminError::NotFound => (
			StatusCode::NOT_FOUND,
			"not_found",
			"the client does not exist",
			None,
		),
		AdminError::Unavailable => return unavailable(),
	};
	let mut response = error_body(status, code, description);
	if let Some(challenge) = challenge {
		response.headers_mut().insert(
			header::WWW_AUTHENTICATE,
			HeaderValue::from_static(challenge),
		);
	}
	response
}
