//! `POST /revoke` (US-014, RFC 7009).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{Extensions, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::{Router, middleware};

use super::client_request::{self, invalid_client, no_cache, refused, unavailable};
use super::security_headers::apply_common_headers;
use super::token::DEFAULT_TOKEN_MAX_BODY_BYTES;
use crate::authorization::application::{RevocationOutcome, TokenRevocation};

pub const REVOCATION_PATH: &str = "/revoke";

#[derive(Clone)]
pub struct RevocationHttpState {
	pub revocation: Arc<TokenRevocation>,
	pub max_body_bytes: usize,
}

impl RevocationHttpState {
	pub fn new(revocation: Arc<TokenRevocation>) -> Self {
		Self {
			revocation,
			max_body_bytes: DEFAULT_TOKEN_MAX_BODY_BYTES,
		}
	}
}

/// The router of the endpoint, to merge into the application.
pub fn build_revocation_router(state: RevocationHttpState) -> Router {
	Router::new()
		.route(REVOCATION_PATH, any(revoke))
		.layer(DefaultBodyLimit::max(state.max_body_bytes))
		.layer(middleware::map_response(no_cache))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn revoke(
	State(state): State<RevocationHttpState>,
	method: Method,
	headers: HeaderMap,
	extensions: Extensions,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let call = client_request::read(&method, &headers, body).into_call(&extensions);
	match state.revocation.handle(call).await {
		RevocationOutcome::Done => StatusCode::OK.into_response(),
		RevocationOutcome::Refused(error) => refused(error),
		RevocationOutcome::InvalidClient { via_header } => invalid_client(via_header),
		RevocationOutcome::Unavailable => unavailable(),
	}
}
