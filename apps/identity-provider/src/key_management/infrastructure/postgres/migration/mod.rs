//! Migraciones `sea-orm-migration` del contexto `key-management`
//! (ADR-002, ADR-003).
//!
//! Todo vive en el esquema `idp_key_management`: las tablas **y** la tabla
//! de historial `seaql_migrations`, propia de este contexto. Las migraciones
//! usan nombres sin calificar y se apoyan en el `search_path` que fija la
//! conexión (ver `pool.rs`); la primera se niega a ejecutarse si el esquema
//! activo es `public` o no está definido.

use sea_orm::DbErr;
use sea_orm_migration::prelude::*;

mod m20261209_000001_keys;
mod m20261209_000002_audit_events;
mod m20261209_000003_outbox;

/// Migrador del contexto. `seaql_migrations` queda en el primer esquema del
/// `search_path`, es decir, en `idp_key_management`.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
	fn migrations() -> Vec<Box<dyn MigrationTrait>> {
		vec![
			Box::new(m20261209_000001_keys::Migration),
			Box::new(m20261209_000002_audit_events::Migration),
			Box::new(m20261209_000003_outbox::Migration),
		]
	}
}

/// Número de migraciones que conoce el código.
pub fn migration_count() -> usize {
	Migrator::migrations().len()
}

/// Ejecuta un script SQL (varias sentencias, protocolo simple).
async fn run_sql(manager: &SchemaManager<'_>, sql: &str) -> Result<(), DbErr> {
	manager.get_connection().execute_unprepared(sql).await?;
	Ok(())
}
