//! Interfaz HTTP (axum) de `identity-and-accounts`.
//!
//! Mismos patrones que las de los demás contextos: borde delgado, errores
//! `{error, error_description}` traducidos en un único módulo, límite de
//! cuerpo y servida solo con TLS (lo exige `app::serve`, NFR-014). Todas las
//! respuestas llevan las cabeceras de seguridad comunes de
//! `audit-and-security` (FR-108, BR-034) y `Cache-Control: no-store`.

mod accounts;
mod admin;
mod cookie;
pub mod error;
pub mod pages;
mod router;
pub mod security_headers;
mod state;

pub use admin::AUDIT_EVENTS_PATH;
pub use cookie::REGISTRATION_COOKIE;
pub use router::{build_router, build_router_guarding_register};
pub use state::IdentityHttpState;

use axum::http::{HeaderMap, header};

/// Valor crudo de `User-Agent`, si es texto. Un valor ilegible cuenta como
/// ausente; el saneado y el límite de 256 caracteres los aplica
/// `RequestContext`.
pub(crate) fn user_agent_of(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::USER_AGENT)
		.map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
}
