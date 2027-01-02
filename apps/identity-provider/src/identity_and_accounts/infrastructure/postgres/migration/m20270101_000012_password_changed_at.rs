//! Cuándo cambió la contraseña por última vez: `authentication` rechaza con
//! ella un inicio de sesión que comprobó la anterior. Nulo: no cambió desde que
//! existe la columna.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(
			manager,
			"ALTER TABLE accounts ADD COLUMN password_changed_at timestamptz",
		)
		.await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(
			manager,
			"ALTER TABLE accounts DROP COLUMN password_changed_at",
		)
		.await
	}
}
