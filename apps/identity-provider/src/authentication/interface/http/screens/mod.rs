//! Server-rendered HTML screens of the sign-in flow (BR-021, NFR-008,
//! NFR-009, NFR-011): in Spanish and working without JavaScript. They are a
//! second primary adapter over the same use cases as the JSON `/authn` API;
//! no rule of the flow lives here.
//!
//! Routes under [`SCREENS_PATH`]:
//! - `GET  /signin/requests/{id}`: entry point, resolves the pending request
//! - `POST /signin/requests/{id}/account`, `/login`, `/cancel`
//! - `POST /signin/requests/{id}/second-factor`, `…/second-factor/email-code`
//! - `POST /signin/requests/{id}/enrollment`, `…/enrollment/totp`,
//!   `…/enrollment/email-code`
//! - `GET  /signin/requests/{id}/recovery`, `POST` the same, `…/code`,
//!   `…/second-factor`, `…/second-factor/email-code`, `…/password`
//! - `GET  /signin/logout`, `POST /signin/logout/confirm`, `/reject`
//! - `GET  /signin/style.css`
//!
//! The pages are answered directly to each post (no redirect), so the
//! `SameSite=Strict` cookies never depend on a redirect chain.
//!
//! Once the outcome was handed over the browser goes back to `authorization`:
//! a redirection when it arrived by navigation, a `meta` refresh after a post
//! (see [`pages::returning`]).

mod form;
mod handlers;
mod logout;
mod markup;
mod pages;
pub(super) mod qr;
mod recovery;

use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware;
use axum::response::Response;
use axum::routing::{MethodRouter, get, post};

use super::state::AuthnHttpState;

/// Prefix of every screen.
pub const SCREENS_PATH: &str = "/signin";
/// The only stylesheet: the content security policy forbids inline styles.
pub const STYLESHEET_PATH: &str = "/signin/style.css";

/// Marks that the request went through the guard and reached its handler.
#[derive(Clone, Copy)]
struct Reached;

/// `guard` (the «is this IP blocked?» layer of the wiring) applied to a screen
/// route: when it refuses the request with a 429, the answer becomes the block
/// screen instead of its JSON body (FR-107).
fn guarded(
	route: MethodRouter<AuthnHttpState>,
	guard: &impl Fn(MethodRouter<AuthnHttpState>) -> MethodRouter<AuthnHttpState>,
) -> MethodRouter<AuthnHttpState> {
	let inner = route.layer(middleware::map_response(|mut response: Response| async {
		response.extensions_mut().insert(Reached);
		response
	}));
	guard(inner).layer(middleware::map_response(block_screen_if_refused))
}

async fn block_screen_if_refused(response: Response) -> Response {
	let refused = response.status() == StatusCode::TOO_MANY_REQUESTS
		&& response.extensions().get::<Reached>().is_none();
	if !refused {
		return response;
	}
	let retry_after = response
		.headers()
		.get(header::RETRY_AFTER)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.parse().ok());
	pages::ip_blocked(retry_after)
}

async fn stylesheet(_: Request) -> ([(header::HeaderName, &'static str); 1], &'static str) {
	(
		[(header::CONTENT_TYPE, "text/css; charset=utf-8")],
		include_str!("style.css"),
	)
}

pub(super) fn routes(
	guard: &impl Fn(MethodRouter<AuthnHttpState>) -> MethodRouter<AuthnHttpState>,
) -> Router<AuthnHttpState> {
	Router::new()
		.route(STYLESHEET_PATH, get(stylesheet))
		.route("/signin/logout", get(logout::entry))
		.route("/signin/logout/confirm", post(logout::confirm))
		.route("/signin/logout/reject", post(logout::reject))
		.route(
			"/signin/requests/{request_id}/recovery",
			guarded(get(recovery::start).post(recovery::request), guard),
		)
		.route(
			"/signin/requests/{request_id}/recovery/code",
			guarded(post(recovery::verify_code), guard),
		)
		.route(
			"/signin/requests/{request_id}/recovery/second-factor",
			guarded(post(recovery::verify_second_factor), guard),
		)
		.route(
			"/signin/requests/{request_id}/recovery/second-factor/email-code",
			guarded(post(recovery::send_second_factor_code), guard),
		)
		.route(
			"/signin/requests/{request_id}/recovery/password",
			guarded(post(recovery::set_password), guard),
		)
		.route("/signin/requests/{request_id}", get(handlers::entry))
		.route(
			"/signin/requests/{request_id}/account",
			post(handlers::account),
		)
		.route(
			"/signin/requests/{request_id}/cancel",
			post(handlers::cancel),
		)
		.route(
			"/signin/requests/{request_id}/login",
			guarded(post(handlers::login), guard),
		)
		.route(
			"/signin/requests/{request_id}/second-factor",
			guarded(post(handlers::verify), guard),
		)
		.route(
			"/signin/requests/{request_id}/second-factor/email-code",
			guarded(post(handlers::send_second_factor_code), guard),
		)
		.route(
			"/signin/requests/{request_id}/enrollment",
			guarded(post(handlers::confirm_enrollment), guard),
		)
		.route(
			"/signin/requests/{request_id}/enrollment/totp",
			guarded(post(handlers::begin_totp), guard),
		)
		.route(
			"/signin/requests/{request_id}/enrollment/email-code",
			guarded(post(handlers::send_enrollment_code), guard),
		)
}
