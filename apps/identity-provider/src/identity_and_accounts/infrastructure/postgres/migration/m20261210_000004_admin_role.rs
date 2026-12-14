//! Rol `admin` de la cuenta (US-017: FR-062, FR-103, FR-104; BR-021).
//!
//! `accounts.admin_role` es obligatorio (`NOT NULL`, sin valor por defecto
//! después de rellenar las filas existentes con `false`). Una cuenta
//! `pendiente` nunca lo tiene (FR-103: el rol solo se otorga a cuentas
//! `activas`); desactivada o en borrado lo conserva (FR-104). Otorgar y
//! retirar el rol es US-018 (segundo corte).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE accounts ADD COLUMN admin_role boolean NOT NULL DEFAULT false;
ALTER TABLE accounts ALTER COLUMN admin_role DROP DEFAULT;
ALTER TABLE accounts ADD CONSTRAINT accounts_admin_role_not_pending CHECK (
	NOT admin_role OR state <> 'pending'
);
"#;

const DOWN: &str = r#"
ALTER TABLE accounts DROP CONSTRAINT accounts_admin_role_not_pending;
ALTER TABLE accounts DROP COLUMN admin_role;
"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
