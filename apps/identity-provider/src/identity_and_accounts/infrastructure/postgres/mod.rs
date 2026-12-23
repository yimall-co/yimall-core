//! Adaptador PostgreSQL (ADR-002, ADR-003): implementa `UnitOfWork` con
//! SeaORM asíncrono. SeaORM no sale de `infrastructure`: las tablas se
//! acceden con las entidades de `entity/`, que se traducen a tipos del
//! dominio en `codec.rs`. El único SQL escrito a mano de los repositorios es
//! el candado consultivo (`pg_advisory_xact_lock`), que el ORM no expresa.
//!
//! - Esquema: todo vive en `idp_identity_and_accounts` ([`SCHEMA`]): las
//!   tablas y su propia `seaql_migrations`. Cada conexión fija `search_path`
//!   a ese esquema; las migraciones (`migration/`, `sea-orm-migration`) las
//!   aplica [`migrate`] en una transacción con candado consultivo. El rol SQL
//!   y sus privilegios son de operación y no se crean aquí.
//!
//!   El pool, la sesión y los errores son copia deliberada de los de
//!   `key-management` con otro esquema: cada contexto es dueño del suyo y no
//!   comparten código de infraestructura (ADR-002).
//! - Transacciones: [`PostgresUnitOfWork::begin`] abre una transacción;
//!   soltarla sin `commit` la descarta.
//! - Los errores de la base se convierten en `DomainError::Unavailable` sin
//!   copiar el SQL ni los valores (NFR-008).
//! - Tablas (T-02): `accounts`, `registration_verifications`,
//!   `verification_sends` y `registration_attempts`, con migraciones SQL crudas
//!   y sin claves foráneas fuera del esquema. T-03 añade `accounts.admin_role`
//!   y las consultas de lectura (`PostgresAccountQueries`).
//! - Tablas (T-04): `second_factors` (secreto TOTP cifrado, `bytea`) y
//!   `backup_codes` (solo hashes), con claves foráneas solo hacia `accounts`.
//! - Tablas (T-05): `outbox`, `outbox_confirmations` y `outbox_failed_events`
//!   (ADR-004: el evento se inserta en la misma transacción que el hecho y la
//!   auditoría) y `audit_events` (auditoría local inmutable y permanente, sin
//!   clave foránea hacia `accounts`; un trigger rechaza `UPDATE`, `DELETE` y
//!   `TRUNCATE`).
//! - Concurrencia: candado consultivo de transacción por correo normalizado
//!   (altas, reemplazos, verificaciones y envíos de ese correo), por IP
//!   (intentos de autorregistro) y por cuenta (factores y códigos de respaldo);
//!   la última alta simultánea ve el resultado de la primera (FR-011).
//!
//! # TLS hacia la base de datos
//!
//! Igual que en los demás contextos, la conexión es **sin TLS** (`sqlx` sin
//! backend TLS): usar solo una base en la misma máquina o en una red
//! privada. Pregunta abierta heredada, sin cambios.

mod audit;
mod codec;
mod entity;
mod error;
mod factor_repositories;
mod migration;
mod outbox;
mod pool;
mod queries;
mod repositories;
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
pub use queries::PostgresAccountQueries;
pub use transaction::PostgresUnitOfWork;
