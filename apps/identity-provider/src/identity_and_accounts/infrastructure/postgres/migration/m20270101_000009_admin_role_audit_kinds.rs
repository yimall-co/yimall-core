//! Tipos de evento de auditoría `admin_role_granted` y `admin_role_revoked`
//! (FR-066, FR-073, US-018). Solo amplía la lista de `audit_events_type_valid`:
//! no toca ninguna fila y el trigger de inmutabilidad no interviene.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified', 'totp_rejected',
	'credentials_verified', 'credentials_rejected', 'account_queried',
	'password_reset', 'admin_role_granted', 'admin_role_revoked', 'audit_queried'
));
"#;

// Con filas de los tipos nuevos la bajada falla en lugar de borrar auditoría
// (NFR-013).
const DOWN: &str = r#"
ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified', 'totp_rejected',
	'credentials_verified', 'credentials_rejected', 'account_queried',
	'password_reset', 'audit_queried'
));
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
