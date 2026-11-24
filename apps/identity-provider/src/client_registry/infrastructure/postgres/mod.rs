//! Adaptador PostgreSQL (D-2): implementa `UnitOfWork` y `ClientQueries`
//! con el cliente síncrono `postgres` y un pool `r2d2`.
//!
//! - Esquema: migraciones SQL versionadas en `migrations/` (incluidas con
//!   `include_str!`) que aplica [`migrate`] de forma idempotente.
//! - Transacciones: [`PostgresUnitOfWork::begin`] toma una conexión del pool
//!   y ejecuta `BEGIN`; soltar la transacción sin `commit` ejecuta
//!   `ROLLBACK`. Las lecturas del agregado dentro de la transacción usan
//!   `SELECT … FOR UPDATE` (D-37): cuando dos transacciones leen para mutar
//!   la misma fila, la segunda espera y ve el estado confirmado por la
//!   primera, así que un initial access token solo se consume una vez
//!   (FR-009, FR-010). El límite por IP se serializa por dirección con
//!   `pg_advisory_xact_lock`.
//! - Los errores de la base se convierten en `DomainError::Unavailable` sin
//!   copiar el SQL ni los valores (NFR-003).
//!
//! # Pregunta abierta: TLS hacia la base de datos
//!
//! La conexión es **sin TLS** (`NoTls`): el SPEC no dice dónde corre la base
//! ni si el tráfico cruza una red no confiable, y este entorno no tiene
//! `cmake` (descarta `aws-lc`, ver D-22). Hasta que una persona lo decida
//! (¿TLS con `rustls` y `ring`? ¿exigir `sslmode=require`?), usar este
//! adaptador solo con una base en la misma máquina o en una red privada.
//! Los hashes viajan por esa conexión, nunca los secretos en claro
//! (NFR-002, NFR-009).

mod codec;
mod error;
mod migrations;
mod pool;
mod queries;
mod session;
#[cfg(test)]
mod tests;
mod transaction;

pub use error::StorageInitError;
pub use migrations::{
	AppliedMigration, MIGRATIONS, Migration, MigrationBackend, MigrationError, MigrationReport,
	migrate, run_migrations,
};
pub use pool::{PgPool, PoolSettings, connect_pool, connect_pool_from_url};
pub use queries::PostgresClientQueries;
pub use transaction::PostgresUnitOfWork;
