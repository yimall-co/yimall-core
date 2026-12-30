//! SeaORM entities of `idp_consent_and_grants` (ADR-005). They never leave
//! `infrastructure`: `codec.rs` translates them.

pub mod applied_notice;
pub mod audit_event;
pub mod consent_result;
pub mod grant;
pub mod outbox_confirmation;
pub mod outbox_failed_event;
pub mod outbox_message;
