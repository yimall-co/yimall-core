//! «Mi cuenta» (US-006 a US-009): cambios de correo pendientes, el enlace con el
//! que la persona cancela su borrado y los tipos de auditoría nuevos.
//!
//! Un borrado sin enlace es de un administrador (BR-014): vale para los que ya
//! estaban en curso.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE email_changes (
	account_id text PRIMARY KEY REFERENCES accounts (sub) ON DELETE CASCADE,
	new_email text NOT NULL,
	code_hash text NOT NULL,
	issued_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	failed_attempts integer NOT NULL,
	CONSTRAINT email_changes_email_normalized CHECK (new_email = lower(new_email)),
	CONSTRAINT email_changes_code_hash_argon2id CHECK (code_hash LIKE '$argon2id$%'),
	CONSTRAINT email_changes_expiry_after_issue CHECK (expires_at > issued_at),
	CONSTRAINT email_changes_attempts_non_negative CHECK (failed_attempts >= 0)
);

-- Solo el hash del enlace; único, porque localiza la cuenta.
ALTER TABLE accounts
	ADD COLUMN cancel_link_hash text,
	ADD CONSTRAINT accounts_cancel_link_shape CHECK (
		cancel_link_hash IS NULL
		OR (state = 'pending_deletion' AND cancel_link_hash ~ '^[0-9a-f]{64}$')
	);
CREATE UNIQUE INDEX accounts_cancel_link_key ON accounts (cancel_link_hash)
	WHERE cancel_link_hash IS NOT NULL;

ALTER TABLE audit_events DROP CONSTRAINT audit_events_type_valid;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_type_valid CHECK (event_type IN (
	'account_registered', 'email_verified', 'registration_code_sent',
	'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
	'backup_codes_generated', 'backup_code_used', 'totp_verified',
	'totp_rejected', 'credentials_verified', 'credentials_rejected',
	'account_queried', 'password_reset', 'admin_role_granted',
	'admin_role_revoked', 'account_deactivated', 'account_reactivated',
	'account_deletion_requested', 'account_deletion_canceled', 'account_deleted',
	'account_notice_failed', 'profile_updated', 'email_changed', 'password_changed',
	'audit_queried'
));
"#;

// Con auditoría de los tipos nuevos la bajada falla en lugar de borrarla
// (NFR-013). Los enlaces enviados dejan de valer.
const DOWN: &str = r#"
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
ALTER TABLE accounts
	DROP CONSTRAINT accounts_cancel_link_shape,
	DROP COLUMN cancel_link_hash;
DROP TABLE email_changes;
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
