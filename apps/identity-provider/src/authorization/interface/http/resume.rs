//! `GET /authorize/resume/{id}` and `GET /authorize/consent/{id}`: the browser
//! comes back from the sign-in or consent screens. Top-level navigations, so
//! the `SameSite=Lax` cookies travel with them.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use super::authorize::{page, see_other};
use super::cookies::authorization_cookie;
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuthorizeHttpState;
use crate::authorization::application::ports::PresentedCookies;
use crate::authorization::application::{
	PageRefusal, ResumeAuthorization, ResumeCall, ResumeOutcome, ReturningFrom,
};
use crate::authorization::domain::AuditContext;

pub const RESUME_PATH: &str = "/authorize/resume/{request_id}";
pub const CONSENT_RETURN_PATH: &str = "/authorize/consent/{request_id}";

#[derive(Clone)]
pub struct ResumeHttpState {
	pub resume: Arc<ResumeAuthorization>,
	/// The same entropy and operation log as `/authorize`.
	pub authorize: AuthorizeHttpState,
}

/// The router of the way back, to merge into the application.
pub fn build_resume_router(state: ResumeHttpState) -> Router {
	Router::new()
		.route(RESUME_PATH, get(from_authentication))
		.route(CONSENT_RETURN_PATH, get(from_consent))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn from_authentication(
	State(state): State<ResumeHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	answer(&state, id, &parts, ReturningFrom::Authentication).await
}

async fn from_consent(
	State(state): State<ResumeHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	answer(&state, id, &parts, ReturningFrom::Consent).await
}

fn cookies(headers: &HeaderMap) -> PresentedCookies {
	PresentedCookies(
		headers
			.get_all(header::COOKIE)
			.iter()
			.filter_map(|value| value.to_str().ok())
			.flat_map(|line| line.split(';'))
			.filter_map(|pair| pair.trim().split_once('='))
			.map(|(name, value)| (name.to_owned(), value.to_owned()))
			.collect(),
	)
}

async fn answer(
	state: &ResumeHttpState,
	id: String,
	parts: &Parts,
	from: ReturningFrom,
) -> Response {
	// `get` also routes `HEAD`, whose answer is dropped: it must not issue.
	if parts.method != Method::GET {
		return StatusCode::METHOD_NOT_ALLOWED.into_response();
	}
	let call = ResumeCall {
		id,
		browser: authorization_cookie(&parts.headers),
		cookies: cookies(&parts.headers),
		from,
		context: AuditContext {
			ip: parts
				.extensions
				.get::<ConnectInfo<SocketAddr>>()
				.map(|ConnectInfo(addr)| addr.ip()),
			correlation_id: None,
		},
	};
	match state.resume.handle(call).await {
		ResumeOutcome::Refused(refusal) => {
			let status = match refusal {
				PageRefusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
				_ => StatusCode::BAD_REQUEST,
			};
			page(&state.authorize, refusal, status)
		}
		ResumeOutcome::Redirect(redirect) => see_other(&state.authorize, redirect.location()),
		ResumeOutcome::Interaction(location) => see_other(&state.authorize, &location),
	}
}
