//! Adaptador PostgreSQL (ADR-002, ADR-003): implementa `UnitOfWork` y
//! `CentralEventQueries` con SeaORM asíncrono. SeaORM no sale de
//! `infrastructure`: las entidades (`entity/`) se traducen a agregados en
//! `codec.rs`.
//!
//! - Esquema: todo vive en `idp_audit_and_security` ([`SCHEMA`]): las tablas y
//!   su propia `seaql_migrations`. Cada conexión fija `search_path` a ese
//!   esquema; las migraciones (`migration/`, `sea-orm-migration`) las aplica
//!   [`migrate`] en una transacción con candado consultivo. El rol SQL y sus
//!   privilegios son de operación y no se crean aquí.
//!
//!   El pool, la sesión y los errores son copia deliberada de los de
//!   `key-management` con otro esquema: cada contexto es dueño del suyo y no
//!   comparten código de infraestructura (ADR-002).
//! - Transacciones: [`PostgresUnitOfWork::begin`] abre una transacción; soltarla
//!   sin `commit` la descarta. La copia del evento y su registro de
//!   idempotencia se guardan en la misma transacción (ADR-004). La unicidad de
//!   `source_event_id` la hace cumplir un índice único (FR-002) y la
//!   inmutabilidad (FR-004), un trigger que rechaza UPDATE y TRUNCATE.
//! - Lecturas ([`PostgresCentralEventQueries`]): sentencias sueltas, sin
//!   transacción ni `FOR UPDATE`.
//! - Los errores de la base se convierten en `DomainError::Unavailable` sin
//!   copiar el SQL ni los valores (NFR-005).
//!
//! # TLS hacia la base de datos
//!
//! Igual que en los demás contextos, la conexión es **sin TLS** (`sqlx` sin
//! backend TLS): usar solo una base en la misma máquina o en una red
//! privada. Pregunta abierta heredada, sin cambios.

mod codec;
mod entity;
mod error;
mod migration;
mod pool;
mod queries;
mod session;
#[cfg(test)]
mod tests;
mod transaction;

pub use error::StorageInitError;
pub use migration::migration_count;
pub use pool::{
	PgPool, PoolSettings, SCHEMA, connect_pool_from_url, connect_pool_in_schema, migrate,
};
pub use queries::{
	PostgresAlertQueries, PostgresAuditEvents, PostgresCentralEventQueries, PostgresIpBlockQueries,
	PostgresPendingSetStore, PostgresStreamQueries, PostgresWebhookDeliveryStore,
};
pub use transaction::PostgresUnitOfWork;
