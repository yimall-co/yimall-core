//! Adaptador PostgreSQL (D-2, ADR-002, ADR-003): implementa `UnitOfWork` y
//! `ClientQueries` con SeaORM asíncrono. SeaORM no sale de
//! `infrastructure`: las entidades (`entity/`) se traducen a agregados y
//! DTOs en `codec.rs`.
//!
//! - Esquema: todo vive en `idp_client_registry` ([`SCHEMA`]): las tablas y
//!   `seaql_migrations`. Cada conexión fija `search_path` a ese esquema; las
//!   migraciones (`migration/`, `sea-orm-migration`) las aplica [`migrate`]
//!   en una transacción con candado consultivo. El rol SQL y sus privilegios
//!   son de operación y no se crean aquí.
//! - Transacciones: [`PostgresUnitOfWork::begin`] abre una transacción;
//!   soltarla sin `commit` la descarta. Las lecturas del agregado dentro de la
//!   transacción usan `SELECT … FOR UPDATE` (D-37): cuando dos transacciones
//!   leen para mutar la misma fila, la segunda espera y ve el estado
//!   confirmado por la primera, así que un initial access token solo se
//!   consume una vez (FR-009, FR-010). El límite por IP se serializa por
//!   dirección con `pg_advisory_xact_lock`.
//! - *Outbox* (ADR-004): los eventos de FR-102 se insertan en la misma
//!   transacción que el cliente y la auditoría; [`PostgresOutboxStore`] es el
//!   lado del relay.
//! - Lecturas ([`PostgresClientQueries`]): sentencias sueltas, sin
//!   transacción ni `FOR UPDATE`.
//! - Los errores de la base se convierten en `DomainError::Unavailable` sin
//!   copiar el SQL ni los valores (NFR-003).
//!
//! # Pregunta abierta: TLS hacia la base de datos
//!
//! La conexión es **sin TLS** (como antes con `NoTls`): `sqlx` se compila sin
//! backend TLS (solo `runtime-tokio`). El SPEC no dice dónde corre la base ni
//! si el tráfico cruza una red no confiable. Hasta que una persona lo decida
//! (¿TLS con `rustls` y `ring`? ¿exigir `sslmode=require`?), usar este
//! adaptador solo con una base en la misma máquina o en una red privada. Los
//! hashes viajan por esa conexión, nunca los secretos en claro (NFR-002,
//! NFR-009).

mod codec;
mod entity;
mod error;
mod migration;
mod outbox;
mod pool;
mod queries;
mod session;
#[cfg(test)]
mod tests;
mod transaction;

pub use error::StorageInitError;
pub use migration::migration_count;
pub use outbox::PostgresOutboxStore;
pub use pool::{
	PgPool, PoolSettings, SCHEMA, connect_pool_from_url, connect_pool_in_schema, migrate,
};
pub use queries::PostgresClientQueries;
pub use transaction::PostgresUnitOfWork;
