//! Entidades SeaORM: reflejan las tablas del esquema
//! `idp_identity_and_accounts` y no salen de `infrastructure`. El dominio
//! nunca las ve: `codec.rs` las traduce hacia y desde los agregados.

pub mod account;
pub mod audit_event;
pub mod backup_code;
pub mod email_change;
pub mod erased_account;
pub mod outbox_confirmation;
pub mod outbox_failed_event;
pub mod outbox_message;
pub mod registration_attempt;
pub mod registration_verification;
pub mod second_factor;
pub mod verification_send;
