//! Adaptadores de `client-registry`: implementan los puertos de la capa de
//! aplicación y del dominio. Sin reglas de negocio.

pub mod admin_auth;
pub mod authorization_acl;
pub mod config;
pub mod consent_acl;
pub mod crypto;
pub mod jwks_http;
pub mod key_management_acl;
pub mod memory;
mod noop_event_publisher;
pub mod postgres;

pub use noop_event_publisher::NoopEventPublisher;
