//! Interfaz HTTP (axum) del registro de clientes.
//!
//! - Registro (RFC 7591): `POST /register`.
//! - Gestión por el cliente (RFC 7592): `GET|PUT|DELETE /register/{client_id}`.
//! - Administración: `/admin/...`.
//!
//! El borde es delgado: cada handler extrae la IP del socket (D-21) y la
//! cabecera `Authorization`, ejecuta un caso de uso síncrono en un hilo
//! bloqueante (`spawn_blocking`) y devuelve su resultado. Un único módulo
//! (`error`) traduce los errores de dominio a HTTP (D-11).

mod admin;
mod error;
mod registration;
mod request;
mod router;
mod state;
mod views;

pub use router::build_router;
pub use state::AppState;
