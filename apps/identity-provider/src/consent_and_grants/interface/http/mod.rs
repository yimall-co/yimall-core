//! HTTP adapter (decision C-02):
//!
//! - `GET`, `POST /consent/requests/{id}`: the consent screen
//! - `GET`, `POST /consent/interactions/{id}`: the same in JSON, for `identity-web`
//! - `GET  /consent/style.css`
//! - `GET  /consent/grants`, `DELETE /consent/grants/{client_id}`: the user
//! - `GET  /admin/consent/grants`,
//!   `DELETE /admin/consent/grants/{sub}/{client_id}`,
//!   `GET  /admin/consent/audit-events`: the administrator
//!
//! Every response carries the common security headers and is not stored.

mod api;
mod csrf;
pub mod descriptions;
mod interaction;
mod markup;
mod pages;
mod request;
mod screen;
mod security_headers;
mod state;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::header;
use axum::middleware;
use axum::routing::{delete, get};

use security_headers::{apply_common_headers, no_store};

pub use csrf::CSRF_COOKIE;
pub use descriptions::{DESCRIBED_CLAIMS, DESCRIBED_SCOPES};
pub use state::{ConsentHttpState, OperationLog, StderrOperationLog};

pub const SCREEN_PATH: &str = "/consent/requests/{id}";
pub const INTERACTION_PATH: &str = "/consent/interactions/{id}";
/// The only stylesheet: the content security policy forbids inline styles.
pub const STYLESHEET_PATH: &str = "/consent/style.css";
pub const USER_GRANTS_PATH: &str = "/consent/grants";
pub const ADMIN_GRANTS_PATH: &str = "/admin/consent/grants";
pub const ADMIN_AUDIT_PATH: &str = "/admin/consent/audit-events";

/// Far above the two fields of the form.
const MAX_BODY_BYTES: usize = 4 * 1024;

/// The router of the context, to merge into the application.
pub fn build_router(state: ConsentHttpState) -> Router {
	Router::new()
		.route(SCREEN_PATH, get(screen::show).post(screen::decide))
		.route(
			INTERACTION_PATH,
			get(interaction::read).post(interaction::decide),
		)
		.route(USER_GRANTS_PATH, get(api::list_own))
		.route("/consent/grants/{client_id}", delete(api::revoke_own))
		.route(ADMIN_GRANTS_PATH, get(api::list_any))
		.route(
			"/admin/consent/grants/{sub}/{client_id}",
			delete(api::revoke_any),
		)
		.route(ADMIN_AUDIT_PATH, get(api::audit_events))
		.layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
		.layer(middleware::map_response(no_store))
		.route(STYLESHEET_PATH, get(stylesheet))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn stylesheet() -> ([(header::HeaderName, &'static str); 1], &'static str) {
	(
		[(header::CONTENT_TYPE, "text/css; charset=utf-8")],
		include_str!("style.css"),
	)
}
