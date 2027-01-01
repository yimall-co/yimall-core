//! Ciclo de vida de la cuenta (US-010, US-021): el borrado en curso en
//! `accounts`, la tabla `erased_accounts` con lo único que queda de una cuenta
//! `borrada` (FR-034) y los tipos de auditoría de los cambios de estado.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE accounts
	ADD COLUMN deletion_due_at timestamptz,
	ADD COLUMN state_before_deletion text,
	ADD CONSTRAINT accounts_deletion_shape CHECK (
		(state = 'pending_deletion'
			AND deletion_due_at IS NOT NULL
			AND state_before_deletion IS NOT NULL
			AND state_before_deletion IN ('active', 'deactivated'))
		OR (state <> 'pending_deletion'
			AND deletion_due_at IS NULL
			AND state_before_deletion IS NULL)
	);
-- La tarea periódica busca las gracias terminadas.
CREATE INDEX accounts_deletion_due_idx ON accounts (deletion_due_at)
	WHERE deletion_due_at IS NOT NULL;

CREATE TABLE erased_accounts (
	sub text PRIMARY KEY,
	terms_version text NOT NULL,
	terms_accepted_at timestamptz NOT NULL,
	erased_at timestamptz NOT NULL,
	CONSTRAINT erased_accounts_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	)
);

ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified',
	'totp_rejected', 'credentials_verified', 'credentials_rejected',
	'account_queried', 'password_reset', 'admin_role_granted',
	'admin_role_revoked', 'account_deactivated', 'account_reactivated',
	'account_deletion_requested', 'account_deletion_canceled', 'account_deleted',
	'account_notice_failed', 'audit_queried'
));
"#;

// Falla si queda alguna cuenta en borrado o auditoría de los tipos nuevos, en
// lugar de perderlas (NFR-013). Las cuentas borradas no se pueden recuperar.
const DOWN: &str = r#"
ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified',
	'totp_rejected', 'credentials_verified', 'credentials_rejected',
	'account_queried', 'password_reset', 'admin_role_granted',
	'admin_role_revoked', 'audit_queried'
));
ALTER TABLE accounts ADD CONSTRAINT accounts_no_deletion_in_progress CHECK (
	state <> 'pending_deletion'
);
ALTER TABLE accounts
	DROP CONSTRAINT accounts_no_deletion_in_progress,
	DROP CONSTRAINT accounts_deletion_shape,
	DROP COLUMN state_before_deletion,
	DROP COLUMN deletion_due_at;
DROP TABLE erased_accounts;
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
