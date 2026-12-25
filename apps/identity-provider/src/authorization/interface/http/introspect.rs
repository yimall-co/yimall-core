//! `POST /introspect` (US-015, RFC 7662).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{Extensions, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::{Json, Router, middleware};
use serde_json::json;

use super::client_request::{self, error_body, invalid_client, no_cache, refused, unavailable};
use super::security_headers::apply_common_headers;
use super::token::DEFAULT_TOKEN_MAX_BODY_BYTES;
use crate::authorization::application::{ActiveToken, IntrospectionEndpoint, IntrospectionOutcome};

pub const INTROSPECTION_PATH: &str = "/introspect";

#[derive(Clone)]
pub struct IntrospectionHttpState {
	pub endpoint: Arc<IntrospectionEndpoint>,
	pub max_body_bytes: usize,
}

impl IntrospectionHttpState {
	pub fn new(endpoint: Arc<IntrospectionEndpoint>) -> Self {
		Self {
			endpoint,
			max_body_bytes: DEFAULT_TOKEN_MAX_BODY_BYTES,
		}
	}
}

/// The router of the endpoint, to merge into the application.
pub fn build_introspection_router(state: IntrospectionHttpState) -> Router {
	Router::new()
		.route(INTROSPECTION_PATH, any(introspect))
		.layer(DefaultBodyLimit::max(state.max_body_bytes))
		.layer(middleware::map_response(no_cache))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn introspect(
	State(state): State<IntrospectionHttpState>,
	method: Method,
	headers: HeaderMap,
	extensions: Extensions,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let call = client_request::read(&method, &headers, body).into_call(&extensions);
	match state.endpoint.handle(call).await {
		IntrospectionOutcome::Active(token) => described(&token),
		IntrospectionOutcome::Inactive => Json(json!({"active": false})).into_response(),
		IntrospectionOutcome::NotAllowed => error_body(
			StatusCode::FORBIDDEN,
			"unauthorized_client",
			"the client may not introspect tokens",
		),
		IntrospectionOutcome::Refused(error) => refused(error),
		IntrospectionOutcome::InvalidClient { via_header } => invalid_client(via_header),
		IntrospectionOutcome::Unavailable => unavailable(),
	}
}

/// FR-096.
fn described(token: &ActiveToken) -> Response {
	Json(json!({
		"active": true,
		"scope": token.scopes.to_string(),
		"client_id": token.client_id.as_str(),
		"sub": token.subject.as_str(),
		"aud": token.audience,
		"iss": token.issuer,
		"exp": token.expires_at.epoch_secs(),
		"iat": token.issued_at.epoch_secs(),
		"jti": token.jti.as_str(),
		"token_type": "Bearer",
	}))
	.into_response()
}
