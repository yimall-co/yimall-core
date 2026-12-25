//! `GET/POST /userinfo` (US-013) with the bearer handling of RFC 6750.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router, middleware};

use super::client_request::{self, ClientRequest, no_cache, unavailable};
use super::security_headers::apply_common_headers;
use super::token::DEFAULT_TOKEN_MAX_BODY_BYTES;
use crate::authorization::application::{UserInfo, UserInfoError, UserInfoResponse};

pub const USERINFO_PATH: &str = "/userinfo";

#[derive(Clone)]
pub struct UserInfoHttpState {
	pub userinfo: Arc<UserInfo>,
	pub max_body_bytes: usize,
}

impl UserInfoHttpState {
	pub fn new(userinfo: Arc<UserInfo>) -> Self {
		Self {
			userinfo,
			max_body_bytes: DEFAULT_TOKEN_MAX_BODY_BYTES,
		}
	}
}

pub fn build_userinfo_router(state: UserInfoHttpState) -> Router {
	Router::new()
		.route(USERINFO_PATH, get(userinfo).post(userinfo))
		.layer(DefaultBodyLimit::max(state.max_body_bytes))
		.layer(middleware::map_response(no_cache))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn userinfo(
	State(state): State<UserInfoHttpState>,
	method: Method,
	headers: HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let request = client_request::read(&method, &headers, body);
	let token = match bearer(&request) {
		Ok(Some(token)) => token,
		// FR-082: without a token there is no error code.
		Ok(None) => return challenge(StatusCode::UNAUTHORIZED, "Bearer"),
		Err(Malformed) => {
			return challenge(StatusCode::BAD_REQUEST, "Bearer error=\"invalid_request\"");
		}
	};
	match state.userinfo.handle(token).await {
		Ok(UserInfoResponse::Json(claims)) => (StatusCode::OK, Json(claims)).into_response(),
		Ok(UserInfoResponse::Jwt(jwt)) => {
			([(header::CONTENT_TYPE, "application/jwt")], jwt).into_response()
		}
		Err(UserInfoError::InvalidToken) => {
			challenge(StatusCode::UNAUTHORIZED, "Bearer error=\"invalid_token\"")
		}
		Err(UserInfoError::InsufficientScope) => challenge(
			StatusCode::FORBIDDEN,
			"Bearer error=\"insufficient_scope\", scope=\"openid\"",
		),
		Err(UserInfoError::Unavailable) => unavailable(),
	}
}

struct Malformed;

/// The access token of the `Authorization` header or of the form body of a
/// POST (RFC 6750, 2.1 and 2.2), never of the query. More than one is a
/// malformed request (3.1).
fn bearer(request: &ClientRequest) -> Result<Option<&str>, Malformed> {
	let in_header = match request.authorization.as_slice() {
		[] => None,
		[only] => {
			let (scheme, token) = only.split_once(' ').unwrap_or((only, ""));
			if scheme.eq_ignore_ascii_case("bearer") {
				let token = token.trim();
				if token.is_empty() {
					return Err(Malformed);
				}
				Some(token)
			} else {
				None
			}
		}
		_ => return Err(Malformed),
	};
	match (in_header, request.form.all("access_token").as_slice()) {
		(token, []) => Ok(token),
		(None, [token]) => Ok(Some(token)),
		_ => Err(Malformed),
	}
}

fn challenge(status: StatusCode, value: &'static str) -> Response {
	let mut response = status.into_response();
	response
		.headers_mut()
		.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static(value));
	response
}
