//! Rutas y capas del router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, header};
use axum::middleware;
use axum::response::Response;
use axum::routing::{delete, get, post};

use super::state::AppState;
use super::{admin, registration};

/// Arma el router. El límite de cuerpo (D-16) y `Cache-Control: no-store`
/// con `Pragma: no-cache` (RFC 7591/7592) valen para todas las respuestas,
/// incluidas las de enrutado y las de error.
pub fn build_router(state: AppState) -> Router {
	let max_body_bytes = state.max_body_bytes;
	Router::new()
		.route("/register", post(registration::register))
		.route(
			"/register/{client_id}",
			get(registration::read)
				.put(registration::update)
				.delete(registration::delete),
		)
		.route("/admin/initial-access-tokens", post(admin::issue_token))
		.route(
			"/admin/initial-access-tokens/{token_id}",
			delete(admin::revoke_token),
		)
		.route("/admin/clients", get(admin::list_clients))
		.route("/admin/clients/{client_id}", get(admin::client_detail))
		.route("/admin/clients/{client_id}/suspend", post(admin::suspend))
		.route(
			"/admin/clients/{client_id}/reactivate",
			post(admin::reactivate),
		)
		.route("/admin/clients/{client_id}/revoke", post(admin::revoke))
		.route("/admin/clients/{client_id}/promote", post(admin::promote))
		.route("/admin/clients/{client_id}/demote", post(admin::demote))
		.route(
			"/admin/clients/{client_id}/rotate-secret",
			post(admin::rotate_secret),
		)
		.route("/admin/audit-events", get(admin::audit_events))
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(no_store))
		.with_state(state)
}

async fn no_store(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
	response
}
