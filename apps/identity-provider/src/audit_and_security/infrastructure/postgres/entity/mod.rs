//! Entidades SeaORM: reflejan las tablas del esquema `idp_audit_and_security`
//! y no salen de `infrastructure`. El dominio nunca las ve: `codec.rs` las
//! traduce hacia y desde los agregados.

pub mod account_client;
pub mod alert;
pub mod audit_event;
pub mod central_event;
pub mod ip_block;
pub mod pending_set;
pub mod processed_event;
pub mod stream;
pub mod webhook_delivery;
