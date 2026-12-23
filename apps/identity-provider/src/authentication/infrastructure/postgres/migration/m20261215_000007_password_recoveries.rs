//! State of the password recovery in progress (US-009: FR-059 to FR-069,
//! BR-013).
//!
//! - `password_recoveries`: a recovery whose code was verified and that waits
//!   for the second factor (if the account has one) and for the new password.
//!   Only the SHA-256 of the handle is stored (NFR-005, NFR-007); the
//!   identifier only as its SHA-256. It is deleted when the password changed
//!   (single use). The SPEC describes no entity for it: it is the provisional
//!   minimum that carries the verified `sub` between the steps.
//! - The recovery code itself lives in `email_codes` (purpose `recovery`),
//!   already shared with the other purposes (BR-008, BR-029).
//! - No foreign keys: the `sub` belongs to `identity-and-accounts`.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE password_recoveries (
	handle_hash text PRIMARY KEY,
	request_id text NOT NULL,
	sub text NOT NULL,
	identifier_hash text NOT NULL,
	browser_id_hash text NOT NULL,
	stage text NOT NULL,
	second_factor_verified boolean NOT NULL,
	created_at timestamptz NOT NULL,
	CONSTRAINT password_recoveries_handle_format CHECK (handle_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT password_recoveries_request_format CHECK (
		request_id ~ '^[A-Za-z0-9._~-]{1,128}$'
	),
	CONSTRAINT password_recoveries_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT password_recoveries_identifier_format CHECK (identifier_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT password_recoveries_browser_format CHECK (browser_id_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT password_recoveries_stage_valid CHECK (
		stage IN ('second_factor', 'new_password', 'applying')
	),
	-- The second factor is pending only while it is not verified.
	CONSTRAINT password_recoveries_stage_shape CHECK (
		stage <> 'second_factor' OR second_factor_verified = false
	)
);

-- Purge of the expired.
CREATE INDEX password_recoveries_created_idx ON password_recoveries (created_at);
"#;

const DOWN: &str = "DROP TABLE password_recoveries;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
