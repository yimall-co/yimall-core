//! `sea-orm-migration` migrations of the `authentication` context (ADR-002,
//! ADR-003).
//!
//! Everything lives in the `idp_authentication` schema: the tables **and** the
//! `seaql_migrations` history table, own to this context. The migrations use
//! unqualified names and rely on the `search_path` that the connection fixes
//! (see `pool.rs`); the first one refuses to run if the active schema is
//! `public` or undefined.

use sea_orm::DbErr;
use sea_orm_migration::prelude::*;

mod m20261214_000001_context_base;
mod m20261214_000002_sessions_and_known_browsers;
mod m20261214_000003_login_attempts;
mod m20261214_000004_session_slots;
mod m20261214_000005_second_factor_state;
mod m20261214_000006_step_up_pending_login;
mod m20261215_000007_password_recoveries;
mod m20261215_000008_outbox;
mod m20261215_000009_audit_events;

/// Migrator of the context. `seaql_migrations` ends up in the first schema of
/// the `search_path`, that is, in `idp_authentication`.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
	fn migrations() -> Vec<Box<dyn MigrationTrait>> {
		vec![
			Box::new(m20261214_000001_context_base::Migration),
			Box::new(m20261214_000002_sessions_and_known_browsers::Migration),
			Box::new(m20261214_000003_login_attempts::Migration),
			Box::new(m20261214_000004_session_slots::Migration),
			Box::new(m20261214_000005_second_factor_state::Migration),
			Box::new(m20261214_000006_step_up_pending_login::Migration),
			Box::new(m20261215_000007_password_recoveries::Migration),
			Box::new(m20261215_000008_outbox::Migration),
			Box::new(m20261215_000009_audit_events::Migration),
		]
	}
}

/// Number of migrations the code knows about.
pub fn migration_count() -> usize {
	Migrator::migrations().len()
}

/// Runs an SQL script (several statements, simple protocol).
async fn run_sql(manager: &SchemaManager<'_>, sql: &str) -> Result<(), DbErr> {
	manager.get_connection().execute_unprepared(sql).await?;
	Ok(())
}
