//! `GET` and `POST /logout` (RP-initiated logout, FR-098) and
//! `GET /logout/resume/{id}`, where the browser comes back from
//! `authentication`.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use super::authorize::{form_pairs, page, pairs, see_other};
use super::cookies::{authorization_cookie, set_authorization_cookie};
use super::error_page::signed_out_page;
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuthorizeHttpState;
use crate::authorization::application::{Logout, LogoutEnd, LogoutStart, PageRefusal};

pub const LOGOUT_PATH: &str = "/logout";
pub const LOGOUT_RETURN_PATH: &str = "/logout/resume/{request_id}";

#[derive(Clone)]
pub struct LogoutHttpState {
	pub logout: Arc<Logout>,
	/// The same entropy and operation log as `/authorize`.
	pub authorize: AuthorizeHttpState,
}

/// The router of the logout, to merge into the application.
pub fn build_logout_router(state: LogoutHttpState) -> Router {
	Router::new()
		.route(LOGOUT_PATH, get(by_query).post(by_form))
		.route(LOGOUT_RETURN_PATH, get(returning))
		.layer(DefaultBodyLimit::max(state.authorize.max_body_bytes))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn by_query(
	State(state): State<LogoutHttpState>,
	method: Method,
	RawQuery(query): RawQuery,
	headers: HeaderMap,
) -> Response {
	// `get` also routes `HEAD`, which must not open a logout.
	if method != Method::GET {
		return StatusCode::METHOD_NOT_ALLOWED.into_response();
	}
	let parameters = pairs(query.unwrap_or_default().as_bytes());
	start(&state, parameters, &headers).await
}

async fn by_form(
	State(state): State<LogoutHttpState>,
	headers: HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	match form_pairs(&headers, body) {
		Ok(parameters) => start(&state, parameters, &headers).await,
		Err(status) => page(&state.authorize, PageRefusal::UnreadableRequest, status),
	}
}

async fn start(
	state: &LogoutHttpState,
	parameters: Vec<(String, String)>,
	headers: &HeaderMap,
) -> Response {
	let browser = authorization_cookie(headers);
	match state.logout.start(parameters, browser).await {
		LogoutStart::Refused(refusal) => refused(state, refusal),
		LogoutStart::Confirm { location, browser } => {
			let mut response = see_other(&state.authorize, &location);
			response
				.headers_mut()
				.append(header::SET_COOKIE, set_authorization_cookie(&browser));
			response
		}
	}
}

async fn returning(
	State(state): State<LogoutHttpState>,
	Path(id): Path<String>,
	method: Method,
	headers: HeaderMap,
) -> Response {
	// It answers once: `HEAD` must not spend the answer.
	if method != Method::GET {
		return StatusCode::METHOD_NOT_ALLOWED.into_response();
	}
	match state
		.logout
		.finish(&id, authorization_cookie(&headers))
		.await
	{
		LogoutEnd::Refused(refusal) => refused(&state, refusal),
		LogoutEnd::Redirect(redirect) => see_other(&state.authorize, redirect.location()),
		LogoutEnd::SignedOut => signed_out_page(),
	}
}

fn refused(state: &LogoutHttpState, refusal: PageRefusal) -> Response {
	let status = match refusal {
		PageRefusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
		_ => StatusCode::BAD_REQUEST,
	};
	page(&state.authorize, refusal, status)
}
