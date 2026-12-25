//! SeaORM entities of `idp_authorization` (ADR-005). They never leave
//! `infrastructure`: `codec.rs` translates them.

pub mod access_token;
pub mod audit_event;
pub mod authorization_code;
pub mod logout_request;
pub mod outbox_confirmation;
pub mod outbox_failed_event;
pub mod outbox_message;
pub mod pending_request;
pub mod refresh_family;
pub mod refresh_token;
pub mod token_attempt;
pub mod used_assertion;
