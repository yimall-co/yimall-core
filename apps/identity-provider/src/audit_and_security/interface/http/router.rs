//! Rutas y capas del router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};

use super::admin;
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuditHttpState;

/// Arma el router. El límite de cuerpo y las cabeceras de seguridad comunes
/// valen para todas las respuestas, incluidas las de enrutado y las de error.
pub fn build_router(state: AuditHttpState) -> Router {
	let max_body_bytes = state.max_body_bytes;
	// API de administración (decisión 8): devuelve `sub`, `client_id` e IP
	// (datos personales), así que no se cachea (FR-035).
	let admin_routes = Router::new()
		.route("/admin/security-events", get(admin::list_security_events))
		.route("/admin/alerts", get(admin::list_alerts))
		.route("/admin/ip-blocks", get(admin::list_ip_blocks))
		.route("/admin/ip-blocks/{ip}/unblock", post(admin::unblock_ip))
		.layer(middleware::map_response(no_store));
	Router::new()
		.merge(admin_routes)
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}
