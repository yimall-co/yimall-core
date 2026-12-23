//! Routes and layers of the router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::middleware;
use axum::routing::{MethodRouter, get, post};

use super::admin::{AUDIT_EVENTS_PATH, list_audit_events};
use super::login::{
	cancel, choose_account, csrf_token, login, resolve, return_from_self_registration,
	start_self_registration,
};
use super::logout;
use super::recovery;
use super::screens;
use super::second_factor::{
	begin_totp, confirm_enrollment, options, send_enrollment_code, send_second_factor_code, verify,
};
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuthnHttpState;

/// Builds the router of the context on its own: an unknown route answers 404.
///
/// Routes (T-02 and T-03):
/// - `GET  /authn/csrf`
/// - `POST /authn/requests/{request_id}/resolve`
/// - `POST /authn/requests/{request_id}/account`
/// - `POST /authn/requests/{request_id}/login`
/// - `POST /authn/requests/{request_id}/cancel`
/// - `POST /authn/requests/{request_id}/self-registration` (T-04)
/// - `POST /authn/requests/{request_id}/registration-return` (T-04)
/// - `POST /authn/logout/resolve` (T-04)
/// - `POST /authn/logout/confirm` (T-04)
/// - `POST /authn/logout/reject` (T-04)
/// - `GET  /authn/requests/{request_id}/second-factor`
/// - `POST /authn/requests/{request_id}/second-factor`
/// - `POST /authn/requests/{request_id}/second-factor/email-code`
/// - `POST /authn/requests/{request_id}/enrollment`
/// - `POST /authn/requests/{request_id}/enrollment/totp`
/// - `POST /authn/requests/{request_id}/enrollment/email-code`
/// - `POST /authn/requests/{request_id}/recovery` (T-06)
/// - `POST /authn/requests/{request_id}/recovery/code` (T-06)
/// - `GET  /authn/requests/{request_id}/recovery/second-factor` (T-06)
/// - `POST /authn/requests/{request_id}/recovery/second-factor` (T-06)
/// - `POST /authn/requests/{request_id}/recovery/second-factor/email-code` (T-06)
/// - `POST /authn/requests/{request_id}/recovery/password` (T-06)
/// - `GET  /admin/authn/audit-events` (T-07a, decision 20)
///
/// The HTML screens of the sign-in flow (BR-021) live under `/signin`; see
/// [`super::screens`]. Their sign-in routes take the same `guard`.
///
/// The body limit, `no-store` and the common security headers apply to every
/// response, including routing and error responses (FR-109, BR-036). Anything
/// else answers 404.
pub fn build_router(state: AuthnHttpState) -> Router {
	layered(routes(|route| route).fallback(not_found), state)
}

/// The router to merge into the full application: an additional layer only on
/// the sign-in endpoints of the end user (password, second factor, factor
/// enrollment and password recovery: FR-107, BR-035), such as the «is this IP
/// blocked?» one of `audit-and-security`, which this context does not import:
/// the wiring injects it. It has no fallback of its own, so it can be merged
/// with the other contexts.
pub fn build_router_guarding_sign_in(
	state: AuthnHttpState,
	guard: impl Fn(MethodRouter<AuthnHttpState>) -> MethodRouter<AuthnHttpState>,
) -> Router {
	layered(routes(guard), state)
}

/// The body limit, `no-store` and the common headers, over every response.
fn layered(router: Router<AuthnHttpState>, state: AuthnHttpState) -> Router {
	let max_body_bytes = state.max_body_bytes;
	router
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

fn routes(
	guard: impl Fn(MethodRouter<AuthnHttpState>) -> MethodRouter<AuthnHttpState>,
) -> Router<AuthnHttpState> {
	screens::routes(&guard)
		.route("/authn/csrf", get(csrf_token))
		.route("/authn/requests/{request_id}/resolve", post(resolve))
		.route("/authn/requests/{request_id}/account", post(choose_account))
		.route("/authn/requests/{request_id}/login", guard(post(login)))
		.route("/authn/requests/{request_id}/cancel", post(cancel))
		.route(
			"/authn/requests/{request_id}/self-registration",
			post(start_self_registration),
		)
		.route(
			"/authn/requests/{request_id}/registration-return",
			post(return_from_self_registration),
		)
		.route("/authn/logout/resolve", post(logout::resolve))
		.route("/authn/logout/confirm", post(logout::confirm))
		.route("/authn/logout/reject", post(logout::reject))
		.route(
			"/authn/requests/{request_id}/second-factor",
			guard(get(options).post(verify)),
		)
		.route(
			"/authn/requests/{request_id}/second-factor/email-code",
			guard(post(send_second_factor_code)),
		)
		.route(
			"/authn/requests/{request_id}/enrollment",
			guard(post(confirm_enrollment)),
		)
		.route(
			"/authn/requests/{request_id}/enrollment/totp",
			guard(post(begin_totp)),
		)
		.route(
			"/authn/requests/{request_id}/enrollment/email-code",
			guard(post(send_enrollment_code)),
		)
		.route(
			"/authn/requests/{request_id}/recovery",
			guard(post(recovery::request)),
		)
		.route(
			"/authn/requests/{request_id}/recovery/code",
			guard(post(recovery::verify_code)),
		)
		.route(
			"/authn/requests/{request_id}/recovery/second-factor",
			guard(get(recovery::options).post(recovery::verify_second_factor)),
		)
		.route(
			"/authn/requests/{request_id}/recovery/second-factor/email-code",
			guard(post(recovery::send_second_factor_code)),
		)
		.route(
			"/authn/requests/{request_id}/recovery/password",
			guard(post(recovery::set_password)),
		)
		.route(AUDIT_EVENTS_PATH, get(list_audit_events))
}

async fn not_found() -> StatusCode {
	StatusCode::NOT_FOUND
}
