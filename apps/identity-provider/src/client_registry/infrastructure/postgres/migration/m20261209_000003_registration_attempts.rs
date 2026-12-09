//! Registros completados por dirección IP, para el límite de BR-005.
//!
//! Cuenta por igual los registros abiertos y los hechos con token (FR-054);
//! los intentos rechazados no se anotan.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE registration_attempts (
	id bigserial PRIMARY KEY,
	ip inet NOT NULL,
	completed_at timestamptz NOT NULL
);

CREATE INDEX registration_attempts_ip_completed_at_idx
	ON registration_attempts (ip, completed_at);
"#;

const DOWN: &str = "DROP TABLE registration_attempts;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
