//! Rutas y capas del router.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::middleware;
use axum::response::Response;
use axum::routing::{MethodRouter, delete, get, post, put};

use super::accounts::{register, resend_code, terms, verify_email};
use super::admin::{
	ACCOUNT_PATH, ADMIN_ROLE_PATH, AUDIT_EVENTS_PATH, CANCEL_DELETION_PATH, DEACTIVATE_PATH,
	REACTIVATE_PATH, cancel_deletion, deactivate, delete_account, grant_admin_role,
	list_audit_events, reactivate, revoke_admin_role,
};
use super::error::json_error;
use super::security_headers::{apply_common_headers, no_store};
use super::state::IdentityHttpState;

/// Arma el router. El límite de cuerpo, `no-store` y las cabeceras de
/// seguridad comunes valen para todas las respuestas, incluidas las de
/// enrutado y las de error. Todas llevan datos personales o credenciales, así
/// que ninguna se cachea.
///
/// Rutas del alta (T-02): `POST /accounts/register`,
/// `POST /accounts/verify-email` y `POST /accounts/resend-code`; y la
/// administración: `GET /admin/accounts/audit-events` (T-05) y `PUT` y
/// `DELETE /admin/accounts/{sub}/admin-role` (US-018) y el ciclo de vida de la
/// cuenta (US-021).
/// Cualquier otra ruta responde 404 `not_found`.
pub fn build_router(state: IdentityHttpState) -> Router {
	build_router_guarding_register(state, |route| route)
}

/// Como [`build_router`], con una capa adicional solo en
/// `POST /accounts/register` (p. ej. la de «¿IP bloqueada?» de
/// `audit-and-security`, que este contexto no importa: la inyecta el
/// cableado). El resto de rutas no se toca.
pub fn build_router_guarding_register(
	state: IdentityHttpState,
	guard: impl FnOnce(MethodRouter<IdentityHttpState>) -> MethodRouter<IdentityHttpState>,
) -> Router {
	let max_body_bytes = state.max_body_bytes;
	Router::new()
		.route("/accounts/register", guard(post(register)))
		.route("/accounts/verify-email", post(verify_email))
		.route("/accounts/resend-code", post(resend_code))
		.route("/accounts/terms", get(terms))
		.route(AUDIT_EVENTS_PATH, get(list_audit_events))
		.route(
			ADMIN_ROLE_PATH,
			put(grant_admin_role).delete(revoke_admin_role),
		)
		.route(ACCOUNT_PATH, delete(delete_account))
		.route(DEACTIVATE_PATH, post(deactivate))
		.route(REACTIVATE_PATH, post(reactivate))
		.route(CANCEL_DELETION_PATH, post(cancel_deletion))
		.fallback(not_found)
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn not_found() -> Response {
	json_error(StatusCode::NOT_FOUND, "not_found", "el recurso no existe")
}
