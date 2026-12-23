//! PostgreSQL adapter (ADR-002, ADR-003): implements `UnitOfWork` and
//! `SessionQueries` with asynchronous SeaORM. SeaORM does not leave
//! `infrastructure`.
//!
//! - Schema: everything lives in `idp_authentication` ([`SCHEMA`]): the tables
//!   and their own `seaql_migrations`. Every connection fixes its `search_path`
//!   to that schema; [`migrate`] applies the migrations (`migration/`,
//!   `sea-orm-migration`) in one transaction with an advisory lock. The SQL
//!   role and its privileges belong to operations and are not created here.
//!
//!   The pool, the transactional session and the errors are a deliberate copy
//!   of those of the other contexts with another schema: each context owns its
//!   own and they share no infrastructure code (ADR-002).
//! - Transactions: [`PostgresUnitOfWork::begin`] opens a transaction; dropping
//!   it without `commit` discards it.
//! - Access to the tables goes through the SeaORM entities of `entity/` and
//!   the translation of `codec.rs` (ADR-005); raw SQL only where the ORM
//!   cannot express the statement, each one justified where it is written.
//! - Database errors become `DomainError::Unavailable` without copying the SQL
//!   or the values (NFR-007).
//! - Tables (T-01): `sessions` (only the hash of the cookie value and of the
//!   browser id, never the values) and `known_browsers`, with raw SQL
//!   migrations, `CHECK` constraints that correlate optional columns and no
//!   foreign keys outside the schema (the `sub` belongs to
//!   `identity-and-accounts`).
//! - Tables (T-02): `login_failures` (one row per failed attempt, sliding
//!   window) and `login_blocks`, keyed by the SHA-256 of the identifier and the
//!   IP; no identifier in clear.
//! - Tables (T-07a): `outbox` with its confirmations and failed events
//!   (ADR-004, FR-106) and `audit_events`, the immutable local trail (US-013,
//!   NFR-010: a trigger rejects `UPDATE`, `DELETE` and `TRUNCATE`; no
//!   expiration, no foreign key). The event and its outbox message are written
//!   in the same transaction as the fact that caused them.
//! - Concurrency: advisory transaction lock per browser (sessions of that
//!   browser, failures of one pair) and partial unique indexes (cookie hash, one open session per
//!   account and browser).
//!
//! # TLS towards the database
//!
//! Like the other contexts, the connection is **without TLS** (`sqlx` without a
//! TLS backend): use only a database on the same machine or in a private
//! network. Inherited open question, unchanged.

mod audit;
mod codec;
mod entity;
mod error;
mod migration;
mod outbox;
mod pool;
mod queries;
mod repositories;
mod session;
#[cfg(test)]
mod tests;
mod transaction;

pub use audit::PostgresAuditQueries;
pub use error::StorageInitError;
pub use migration::migration_count;
pub use outbox::PostgresOutboxStore;
pub use pool::{
	PgPool, PoolSettings, SCHEMA, connect_pool_from_url, connect_pool_in_schema, migrate,
};
pub use queries::{PostgresLockoutQueries, PostgresSessionQueries};
pub use transaction::PostgresUnitOfWork;
