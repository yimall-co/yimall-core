//! Adaptador PostgreSQL (ADR-002, ADR-003): implementa `UnitOfWork` y
//! `KeyQueries` con SeaORM asíncrono. SeaORM no sale de `infrastructure`: las
//! entidades (`entity/`) se traducen a agregados en `codec.rs`.
//!
//! - Esquema: todo vive en `idp_key_management` ([`SCHEMA`]): las tablas y su
//!   propia `seaql_migrations`. Cada conexión fija `search_path` a ese
//!   esquema; las migraciones (`migration/`, `sea-orm-migration`) las aplica
//!   [`migrate`] en una transacción con candado consultivo. El rol SQL y sus
//!   privilegios son de operación y no se crean aquí.
//!
//!   El pool, la sesión y los errores son copia deliberada de los de
//!   `client-registry` con otro esquema: cada contexto es dueño del suyo y no
//!   comparten código de infraestructura (ADR-002).
//! - Transacciones: [`PostgresUnitOfWork::begin`] abre una transacción; soltarla
//!   sin `commit` la descarta. Las lecturas del agregado dentro de la
//!   transacción usan `SELECT … FOR UPDATE` (ADR-002); la clave y su evento de
//!   auditoría se guardan en la misma transacción (FR-037). La unicidad de la
//!   clave activa y de la siguiente por algoritmo la hacen cumplir índices
//!   únicos parciales (NFR-007).
//! - *Outbox* (ADR-004): las tablas `outbox`, `outbox_confirmations` y
//!   `outbox_failed_events` están en el mismo esquema; el evento se inserta en
//!   la misma transacción que la clave y la auditoría ([`PostgresUnitOfWork`])
//!   y [`PostgresOutboxStore`] es el lado del relay (`FOR UPDATE SKIP LOCKED`).
//! - Lecturas ([`PostgresKeyQueries`]): sentencias sueltas, sin transacción ni
//!   `FOR UPDATE`.
//! - Los errores de la base se convierten en `DomainError::Unavailable` sin
//!   copiar el SQL ni los valores (NFR-001).
//! - Material privado: solo se guarda cifrado (columnas `private_*`); nunca en
//!   claro (FR-031).
//!
//! # TLS hacia la base de datos
//!
//! Igual que en `client-registry`, la conexión es **sin TLS** (`sqlx` sin
//! backend TLS): usar solo una base en la misma máquina o en una red
//! privada. Pregunta abierta heredada, sin cambios.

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
pub use queries::PostgresKeyQueries;
pub use transaction::PostgresUnitOfWork;
