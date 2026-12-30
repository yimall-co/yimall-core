//! PostgreSQL adapter of `consent-and-grants` (ADR-002, ADR-003, ADR-005):
//! SeaORM entities in `entity/`, translated to the domain in `codec.rs`.
//! SeaORM does not leave `infrastructure`.
//!
//! - Schema: everything lives in `idp_consent_and_grants` ([`SCHEMA`]), with
//!   its own `seaql_migrations`. The SQL role and its privileges belong to
//!   operations. The pool, session, errors and outbox are a deliberate copy of
//!   those of `authorization`: each context owns its infrastructure (ADR-002).
//! - Hand-written SQL: the migrations, the start-up of `pool.rs`, the advisory
//!   locks of `transaction.rs` and one `jsonb` operator of `repositories.rs`.
//! - Concurrency: the write repositories lock their rows (`FOR UPDATE`) under
//!   READ COMMITTED; the first grant of a pair, which has no row yet, relies
//!   on the advisory locks. The queries never lock.
//!
//! The connection has no TLS, as in the other contexts: use only a database on
//! the same host or a private network.

mod codec;
mod entity;
mod error;
mod migration;
mod outbox;
mod pool;
mod queries;
mod repositories;
mod session;
mod transaction;

pub use error::StorageInitError;
pub use migration::migration_count;
pub use outbox::PostgresOutboxStore;
pub use pool::{
	PgPool, PoolSettings, SCHEMA, connect_pool_from_url, connect_pool_in_schema, migrate,
};
pub use queries::PostgresQueries;
pub use transaction::PostgresUnitOfWork;
