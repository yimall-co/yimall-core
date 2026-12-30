//! Entidades SeaORM: reflejan las tablas del esquema `idp_client_registry`
//! y no salen de `infrastructure`. El dominio nunca las ve: `codec.rs` las
//! traduce hacia y desde los agregados.

pub mod audit_event;
pub mod client;
pub mod initial_access_token;
pub mod outbox_confirmation;
pub mod outbox_failed_event;
pub mod outbox_message;
pub mod registration_attempt;
