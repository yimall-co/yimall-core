//! Migrations of `consent-and-grants` (ADR-002, ADR-003). Everything,
//! including the `seaql_migrations` history, lives in
//! `idp_consent_and_grants`; the names are unqualified and rely on the
//! `search_path` of the connection (`pool.rs`).

use sea_orm::DbErr;
use sea_orm_migration::prelude::*;

mod m20261230_000001_context_base;
mod m20261230_000002_grants;
mod m20261230_000003_outbox;
mod m20261230_000004_audit_events;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
	fn migrations() -> Vec<Box<dyn MigrationTrait>> {
		vec![
			Box::new(m20261230_000001_context_base::Migration),
			Box::new(m20261230_000002_grants::Migration),
			Box::new(m20261230_000003_outbox::Migration),
			Box::new(m20261230_000004_audit_events::Migration),
		]
	}
}

/// Number of migrations the code knows.
pub fn migration_count() -> usize {
	Migrator::migrations().len()
}

/// Runs a script of several statements (simple protocol).
async fn run_sql(manager: &SchemaManager<'_>, sql: &str) -> Result<(), DbErr> {
	manager.get_connection().execute_unprepared(sql).await?;
	Ok(())
}
