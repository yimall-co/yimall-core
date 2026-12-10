//! Rutas y capas del router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};

use super::ssf;

use super::admin;
use super::security_headers::{apply_common_headers, no_store};
use super::state::AuditHttpState;

/// Ruta de la consulta de la auditoría propia (decisión 8).
pub const AUDIT_EVENTS_PATH: &str = "/admin/audit-events";

/// Arma el router. El límite de cuerpo y las cabeceras de seguridad comunes
/// valen para todas las respuestas, incluidas las de enrutado y las de error.
pub fn build_router(state: AuditHttpState) -> Router {
	build_router_at(state, AUDIT_EVENTS_PATH)
}

/// Como [`build_router`] con otra ruta para la consulta de la auditoría
/// propia. Existe porque `client-registry` ya sirve `GET /admin/audit-events`
/// (su propia auditoría) y dos rutas iguales no pueden convivir en un mismo
/// router: quien compone la aplicación elige una ruta libre.
pub fn build_router_at(state: AuditHttpState, audit_events_path: &str) -> Router {
	let max_body_bytes = state.max_body_bytes;
	// API de administración (decisión 8): devuelve `sub`, `client_id` e IP
	// (datos personales), así que no se cachea (FR-035).
	let admin_routes = Router::new()
		.route("/admin/security-events", get(admin::list_security_events))
		.route("/admin/alerts", get(admin::list_alerts))
		.route(audit_events_path, get(admin::list_audit_events))
		.route("/admin/ip-blocks", get(admin::list_ip_blocks))
		.route("/admin/ip-blocks/{ip}/unblock", post(admin::unblock_ip))
		.route("/admin/streams/{client_id}", get(admin::get_stream))
		.route(
			"/admin/streams/{client_id}/disable",
			post(admin::disable_stream),
		)
		.layer(middleware::map_response(no_store));
	// API de streams del cliente receptor (decisión 8): devuelve la
	// configuración del cliente, así que tampoco se cachea.
	let ssf_routes = Router::new()
		.route(
			"/ssf/stream",
			post(ssf::create_stream)
				.get(ssf::read_stream)
				.patch(ssf::update_stream)
				.put(ssf::update_stream)
				.delete(ssf::delete_stream),
		)
		.route(
			"/ssf/status",
			get(ssf::read_status).post(ssf::update_status),
		)
		.route("/ssf/verify", post(ssf::verify_stream))
		.route("/ssf/poll", post(ssf::poll_sets))
		.layer(middleware::map_response(no_store));
	Router::new()
		.merge(admin_routes)
		.merge(ssf_routes)
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}
