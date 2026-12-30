//! Rutas y capas del router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, header};
use axum::middleware;
use axum::response::Response;
use axum::routing::{MethodRouter, delete, get, post};

use super::state::AppState;
use super::{admin, registration};
use crate::shared_kernel::security_headers as common;

/// Arma el router. El límite de cuerpo (D-16), `Cache-Control: no-store` con
/// `Pragma: no-cache` (RFC 7591/7592) y las cabeceras de seguridad comunes de
/// `audit-and-security` (FR-030 a FR-033, BR-010; FR-043 de key-management)
/// valen para todas las respuestas, incluidas las de enrutado y las de error.
pub fn build_router(state: AppState) -> Router {
	build_router_guarding_register(state, |route| route)
}

/// Como [`build_router`], con una capa adicional solo en `POST /register`
/// (la de «¿IP bloqueada?» de `audit-and-security`, FR-104, que este contexto
/// no importa: la inyecta el cableado). El resto de rutas no se toca.
pub fn build_router_guarding_register(
	state: AppState,
	guard: impl FnOnce(MethodRouter<AppState>) -> MethodRouter<AppState>,
) -> Router {
	let max_body_bytes = state.max_body_bytes;
	Router::new()
		.route("/register", guard(post(registration::register)))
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
		.layer(middleware::map_response(security_headers))
		.with_state(state)
}

async fn no_store(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
	response
}

async fn security_headers(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(
		header::STRICT_TRANSPORT_SECURITY,
		HeaderValue::from_static(common::STRICT_TRANSPORT_SECURITY),
	);
	headers.insert(
		header::X_CONTENT_TYPE_OPTIONS,
		HeaderValue::from_static(common::X_CONTENT_TYPE_OPTIONS),
	);
	headers.insert(
		header::REFERRER_POLICY,
		HeaderValue::from_static(common::REFERRER_POLICY),
	);
	headers.insert(
		header::CONTENT_SECURITY_POLICY,
		HeaderValue::from_static(common::CONTENT_SECURITY_POLICY),
	);
	response
}
