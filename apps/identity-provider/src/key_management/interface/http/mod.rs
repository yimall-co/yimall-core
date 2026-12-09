//! Interfaz HTTP pública (axum) de `key-management`.
//!
//! Mismos patrones que la de `client-registry`: borde delgado, errores
//! `{error, error_description}` traducidos en un único módulo, límite de
//! cuerpo y servida solo con TLS (lo exige `app::serve`, NFR-002).
//! Todas las respuestas llevan las cabeceras de seguridad comunes de
//! `audit-and-security` (FR-043, BR-017).

mod admin;
mod error;
mod publication;
mod router;
mod state;
mod views;

pub use router::build_router;
pub use state::KeyHttpState;
