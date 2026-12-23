//! Bounded context `authentication`: sessions of the Identity Provider
//! (SSO, `acr`/`amr`, known browsers). Sibling of `identity_and_accounts`,
//! `key_management` and `audit_and_security` in the same crate; it shares no
//! tables, repositories or types with them (ADR-002): its PostgreSQL schema is
//! `idp_authentication`.
//!
//! T-01 (US-006 base, US-015) delivers the foundation: value objects and the
//! `Session` aggregate with its policies (BR-005 to BR-007), the ports, the
//! `UnitOfWork`, the in-memory and PostgreSQL adapters and the common
//! security-header layer. Login, second factor, lockout, recovery, outbox and
//! audit arrive with the following tasks.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
