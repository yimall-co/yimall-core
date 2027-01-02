//! Migraciones `sea-orm-migration` del contexto `identity-and-accounts`
//! (ADR-002, ADR-003).
//!
//! Todo vive en el esquema `idp_identity_and_accounts`: las tablas **y** la
//! tabla de historial `seaql_migrations`, propia de este contexto. Las
//! migraciones usan nombres sin calificar y se apoyan en el `search_path` que
//! fija la conexión (ver `pool.rs`); la primera se niega a ejecutarse si el
//! esquema activo es `public` o no está definido.

use sea_orm::DbErr;
use sea_orm_migration::prelude::*;

mod m20261210_000001_context_base;
mod m20261210_000002_accounts_and_verifications;
mod m20261210_000003_registration_counters;
mod m20261210_000004_admin_role;
mod m20261210_000005_second_factors;
mod m20261210_000006_outbox;
mod m20261210_000007_audit_events;
mod m20261215_000008_password_reset_audit_kind;
mod m20270101_000009_admin_role_audit_kinds;
mod m20270101_000010_account_lifecycle;
mod m20270101_000011_my_account;
mod m20270101_000012_password_changed_at;

/// Migrador del contexto. `seaql_migrations` queda en el primer esquema del
/// `search_path`, es decir, en `idp_identity_and_accounts`.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
	fn migrations() -> Vec<Box<dyn MigrationTrait>> {
		vec![
			Box::new(m20261210_000001_context_base::Migration),
			Box::new(m20261210_000002_accounts_and_verifications::Migration),
			Box::new(m20261210_000003_registration_counters::Migration),
			Box::new(m20261210_000004_admin_role::Migration),
			Box::new(m20261210_000005_second_factors::Migration),
			Box::new(m20261210_000006_outbox::Migration),
			Box::new(m20261210_000007_audit_events::Migration),
			Box::new(m20261215_000008_password_reset_audit_kind::Migration),
			Box::new(m20270101_000009_admin_role_audit_kinds::Migration),
			Box::new(m20270101_000010_account_lifecycle::Migration),
			Box::new(m20270101_000011_my_account::Migration),
			Box::new(m20270101_000012_password_changed_at::Migration),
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
