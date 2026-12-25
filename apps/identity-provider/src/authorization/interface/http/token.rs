//! `POST /token` (US-008, US-019).

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{Extensions, HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, any};
use axum::{Json, Router, middleware};
use serde_json::json;

use super::client_request::{self, error_body, invalid_client, no_cache, refused, unavailable};
use super::security_headers::apply_common_headers;
use crate::authorization::application::{TokenCall, TokenEndpoint, TokenOutcome, TokenResponse};

pub const TOKEN_PATH: &str = "/token";
/// Ample for a form with a `client_assertion`.
pub const DEFAULT_TOKEN_MAX_BODY_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct TokenHttpState {
	pub endpoint: Arc<TokenEndpoint>,
	pub max_body_bytes: usize,
}

impl TokenHttpState {
	pub fn new(endpoint: Arc<TokenEndpoint>) -> Self {
		Self {
			endpoint,
			max_body_bytes: DEFAULT_TOKEN_MAX_BODY_BYTES,
		}
	}
}

/// The router of the endpoint, to merge into the application. `guard` wraps
/// the route with the IP block of `audit-and-security` (FR-142, FR-143); it
/// must use `MethodRouter::layer`, which covers every method.
pub fn build_token_router(
	state: TokenHttpState,
	guard: impl FnOnce(MethodRouter<TokenHttpState>) -> MethodRouter<TokenHttpState>,
) -> Router {
	Router::new()
		.route(TOKEN_PATH, guard(any(token)))
		.layer(DefaultBodyLimit::max(state.max_body_bytes))
		.layer(middleware::map_response(no_cache))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn token(
	State(state): State<TokenHttpState>,
	method: Method,
	headers: HeaderMap,
	extensions: Extensions,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let request = client_request::read(&method, &headers, body);
	let ip = extensions
		.get::<ConnectInfo<SocketAddr>>()
		.map(|ConnectInfo(address)| address.ip().to_canonical());
	let call = TokenCall {
		well_formed: request.well_formed,
		form: request.form,
		authorization: request.authorization,
		ip,
	};
	match state.endpoint.handle(call).await {
		TokenOutcome::Issued(response) => issued(response),
		TokenOutcome::Refused(error) => refused(error),
		TokenOutcome::InvalidClient { via_header } => invalid_client(via_header),
		TokenOutcome::RateLimited { retry_after_secs } => rate_limited(retry_after_secs),
		TokenOutcome::Unavailable => unavailable(),
	}
}

fn issued(tokens: TokenResponse) -> Response {
	let mut body = json!({
		"access_token": tokens.access_token,
		"token_type": "Bearer",
		"expires_in": tokens.expires_in,
		"scope": tokens.scope,
	});
	if let Some(id_token) = tokens.id_token {
		body["id_token"] = id_token.into();
	}
	if let Some(refresh_token) = tokens.refresh_token {
		body["refresh_token"] = refresh_token.into();
	}
	(StatusCode::OK, Json(body)).into_response()
}

fn rate_limited(retry_after_secs: i64) -> Response {
	let mut response = error_body(
		StatusCode::TOO_MANY_REQUESTS,
		"too_many_requests",
		"too many failed requests",
	);
	response
		.headers_mut()
		.insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
	response
}
