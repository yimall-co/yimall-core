//! `GET` and `POST /authorize` (FR-001). This edge only decodes the parameters
//! and writes the answer; every rule is in the use case.
//!
//! Redirections are `303 See Other`, so a `POST` is never repeated on the
//! next hop (RFC 9700, 4.12).

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use url::form_urlencoded;

use super::cookies::{authorization_cookie, set_authorization_cookie};
use super::error_page::error_page;
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuthorizeHttpState;
use crate::authorization::application::ports::random;
use crate::authorization::application::{AuthorizeOutcome, PageRefusal};

pub const AUTHORIZE_PATH: &str = "/authorize";

/// The router of the endpoint, to merge into the application: it has no
/// fallback of its own.
pub fn build_router(state: AuthorizeHttpState) -> Router {
	Router::new()
		.route(AUTHORIZE_PATH, get(by_query).post(by_form))
		.layer(DefaultBodyLimit::max(state.max_body_bytes))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

pub(super) fn pairs(encoded: &[u8]) -> Vec<(String, String)> {
	form_urlencoded::parse(encoded).into_owned().collect()
}

async fn by_query(
	State(state): State<AuthorizeHttpState>,
	RawQuery(query): RawQuery,
	headers: HeaderMap,
) -> Response {
	let parameters = pairs(query.unwrap_or_default().as_bytes());
	answer(&state, parameters, &headers).await
}

async fn by_form(
	State(state): State<AuthorizeHttpState>,
	headers: HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	// Without readable parameters there is no URI to trust: the page.
	match form_pairs(&headers, body) {
		Ok(parameters) => answer(&state, parameters, &headers).await,
		Err(status) => page(&state, PageRefusal::UnreadableRequest, status),
	}
}

/// The pairs of a form body, or the status to answer with.
pub(super) fn form_pairs(
	headers: &HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> Result<Vec<(String, String)>, StatusCode> {
	let is_form = headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| {
			mime.trim()
				.eq_ignore_ascii_case("application/x-www-form-urlencoded")
		});
	match body {
		Ok(body) if is_form => Ok(pairs(&body)),
		Ok(_) => Err(StatusCode::BAD_REQUEST),
		Err(rejection) => Err(rejection.status()),
	}
}

async fn answer(
	state: &AuthorizeHttpState,
	parameters: Vec<(String, String)>,
	headers: &HeaderMap,
) -> Response {
	let outcome = state
		.authorize
		.handle(parameters, authorization_cookie(headers))
		.await;
	match outcome {
		AuthorizeOutcome::Refused(refusal) => {
			let status = match refusal {
				PageRefusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
				_ => StatusCode::BAD_REQUEST,
			};
			page(state, refusal, status)
		}
		AuthorizeOutcome::Redirect(redirect) => see_other(state, redirect.location()),
		AuthorizeOutcome::Started(started) => {
			let mut response = see_other(state, &started.location);
			response.headers_mut().append(
				header::SET_COOKIE,
				set_authorization_cookie(&started.browser),
			);
			response
		}
	}
}

pub(super) fn see_other(state: &AuthorizeHttpState, location: &str) -> Response {
	match HeaderValue::from_str(location) {
		Ok(value) => (StatusCode::SEE_OTHER, [(header::LOCATION, value)]).into_response(),
		// A registered URI that cannot travel in a header.
		Err(_) => page(
			state,
			PageRefusal::UnregisteredRedirectUri,
			StatusCode::BAD_REQUEST,
		),
	}
}

pub(super) fn page(
	state: &AuthorizeHttpState,
	refusal: PageRefusal,
	status: StatusCode,
) -> Response {
	let correlation_id = random::<16>(state.entropy.as_ref()).map_or_else(
		|_| "no-disponible".to_owned(),
		|bytes| bytes.iter().map(|b| format!("{b:02x}")).collect(),
	);
	state.log.error_page(&correlation_id, refusal.as_str());
	error_page(status, &correlation_id)
}
