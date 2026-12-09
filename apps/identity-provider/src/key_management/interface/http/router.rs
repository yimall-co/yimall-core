//! Rutas y capas del router público.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, header};
use axum::middleware;
use axum::response::Response;
use axum::routing::{get, post};

use super::state::KeyHttpState;
use super::{admin, publication};
use crate::shared_kernel::security_headers;

/// Arma el router. El límite de cuerpo y las cabeceras de seguridad comunes
/// valen para todas las respuestas, incluidas las de enrutado y las de error.
pub fn build_router(state: KeyHttpState) -> Router {
	let max_body_bytes = state.max_body_bytes;
	// API de administración (decisión 8): respuestas con el identificador del
	// administrador en la auditoría, así que no se cachean (FR-035).
	let admin_routes = Router::new()
		.route("/admin/keys", get(admin::list_keys))
		.route("/admin/keys/{kid}/revoke", post(admin::revoke))
		.route("/admin/keys/rotate/{alg}", post(admin::rotate))
		.route("/admin/key-events", get(admin::list_events))
		.layer(middleware::map_response(no_store));
	Router::new()
		.merge(admin_routes)
		.route("/jwks.json", get(publication::jwks))
		.route(
			"/.well-known/openid-configuration",
			get(publication::openid_configuration),
		)
		.route(
			"/.well-known/ssf-configuration",
			get(publication::ssf_configuration),
		)
		.layer(DefaultBodyLimit::max(max_body_bytes))
		.layer(middleware::map_response(security_headers))
		.with_state(state)
}

/// `Cache-Control: no-store` de las respuestas de administración.
async fn no_store(mut response: Response) -> Response {
	response
		.headers_mut()
		.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
}

/// Cabeceras de seguridad comunes de `audit-and-security` (FR-030 a FR-033,
/// BR-017). `Cache-Control: no-store` (FR-035) lo añade solo la API de
/// administración: el JWKS y el descubrimiento no llevan tokens, códigos ni
/// datos personales (FR-027 mantiene su caché de 1 hora).
async fn security_headers(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(
		header::STRICT_TRANSPORT_SECURITY,
		HeaderValue::from_static(security_headers::STRICT_TRANSPORT_SECURITY),
	);
	headers.insert(
		header::X_CONTENT_TYPE_OPTIONS,
		HeaderValue::from_static(security_headers::X_CONTENT_TYPE_OPTIONS),
	);
	headers.insert(
		header::REFERRER_POLICY,
		HeaderValue::from_static(security_headers::REFERRER_POLICY),
	);
	headers.insert(
		header::CONTENT_SECURITY_POLICY,
		HeaderValue::from_static(security_headers::CONTENT_SECURITY_POLICY),
	);
	response
}
