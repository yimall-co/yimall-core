//! Nuevo tipo de evento de auditoría `password_reset` (FR-039, FR-073; T-05
//! de `authentication`): la contraseña de una cuenta se reemplazó al
//! recuperarla. Solo se amplía la lista permitida de `audit_events_type_valid`
//! (`IS NOT NULL` ya lo exige `event_type NOT NULL`); no se toca ninguna fila
//! y el trigger de inmutabilidad no interviene (no hay UPDATE ni DELETE).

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
	'password_reset', 'audit_queried'
));
"#;

// Al deshacer, las filas `password_reset` ya guardadas impedirían restaurar la
// restricción anterior: la bajada falla en lugar de borrar auditoría
// (NFR-013).
const DOWN: &str = r#"
ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified', 'totp_rejected',
	'credentials_verified', 'credentials_rejected', 'account_queried',
	'audit_queried'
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
