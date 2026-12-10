//! Migraciones `sea-orm-migration` del contexto `audit-and-security`
//! (ADR-002, ADR-003).
//!
//! Todo vive en el esquema `idp_audit_and_security`: las tablas **y** la tabla
//! de historial `seaql_migrations`, propia de este contexto. Las migraciones
//! usan nombres sin calificar y se apoyan en el `search_path` que fija la
//! conexión (ver `pool.rs`); la primera se niega a ejecutarse si el esquema
//! activo es `public` o no está definido.

use sea_orm::DbErr;
use sea_orm_migration::prelude::*;

mod m20261209_000001_central_events;
mod m20261209_000002_processed_events;
mod m20261209_000003_alerts;
mod m20261209_000004_ip_blocks;
mod m20261209_000005_webhook_deliveries;
mod m20261210_000006_streams;
mod m20261210_000007_pending_sets;
mod m20261210_000008_account_client_ids;
mod m20261210_000009_central_events_correlation;
mod m20261210_000010_pending_set_delivery;
mod m20261210_000011_audit_events;

/// Migrador del contexto. `seaql_migrations` queda en el primer esquema del
/// `search_path`, es decir, en `idp_audit_and_security`.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
	fn migrations() -> Vec<Box<dyn MigrationTrait>> {
		vec![
			Box::new(m20261209_000001_central_events::Migration),
			Box::new(m20261209_000002_processed_events::Migration),
			Box::new(m20261209_000003_alerts::Migration),
			Box::new(m20261209_000004_ip_blocks::Migration),
			Box::new(m20261209_000005_webhook_deliveries::Migration),
			Box::new(m20261210_000006_streams::Migration),
			Box::new(m20261210_000007_pending_sets::Migration),
			Box::new(m20261210_000008_account_client_ids::Migration),
			Box::new(m20261210_000009_central_events_correlation::Migration),
			Box::new(m20261210_000010_pending_set_delivery::Migration),
			Box::new(m20261210_000011_audit_events::Migration),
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
