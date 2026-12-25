//! PostgreSQL adapter of `authorization` (ADR-002, ADR-003, ADR-005): SeaORM
//! entities in `entity/`, translated to the domain in `codec.rs`. SeaORM does
//! not leave `infrastructure`.
//!
//! - Schema: everything lives in `idp_authorization` ([`SCHEMA`]), with its
//!   own `seaql_migrations`. The SQL role and its privileges belong to
//!   operations. The pool, session, errors and outbox are a deliberate copy of
//!   those of `identity-and-accounts`: each context owns its infrastructure
//!   (ADR-002).
//! - Hand-written SQL: only the migrations, the advisory locks of issuance and
//!   revocation (decision D-13) and, at start-up, the advisory lock, the
//!   catalogue lookup and `CREATE SCHEMA` of `pool.rs`.
//! - Secrets (codes, refresh tokens, request ids, browser bindings, assertion
//!   `jti`s) are stored only as SHA-256 digests (NFR-003, NFR-004).
//! - Concurrency: the write repositories lock their rows (`FOR UPDATE`) under
//!   READ COMMITTED, so a second exchange or refresh waits and then sees what
//!   the first one committed. The queries never lock.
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
