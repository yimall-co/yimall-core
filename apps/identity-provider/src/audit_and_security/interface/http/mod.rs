//! Interfaz HTTP (axum) de `audit-and-security`.
//!
//! Mismos patrones que la de `key-management`: borde delgado, errores
//! `{error, error_description}` traducidos en un único módulo, límite de
//! cuerpo y servida solo con TLS (lo exige `app::serve`, NFR-004).
//! [`security_headers`] es el middleware de las cabeceras comunes (FR-030 a
//! FR-035) que cada contexto puede aplicar en su propio router.

mod admin;
mod blocked_ip;
mod client_ip;
mod error;
mod router;
pub mod security_headers;
mod ssf;
mod state;
mod views;

pub use blocked_ip::{BLOCK_QUERY_TIMEOUT, reject_blocked_ip};
pub use client_ip::{CLIENT_IP_HEADER, resolve_client_ip};
pub use router::{AUDIT_EVENTS_PATH, build_router, build_router_at};
pub use state::AuditHttpState;
