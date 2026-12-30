//! Grants, results of the consent screen and the notices already applied.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
-- One grant per user and client (FR-024); it never expires (FR-025).
CREATE TABLE grants (
	sub text NOT NULL,
	client_id text NOT NULL,
	scopes jsonb NOT NULL,
	claims jsonb NOT NULL,
	first_granted_at timestamptz NOT NULL,
	last_extended_at timestamptz NOT NULL,
	PRIMARY KEY (sub, client_id),
	CONSTRAINT grants_scopes_not_empty
		CHECK (jsonb_typeof(scopes) = 'array' AND scopes <> '[]'::jsonb),
	CONSTRAINT grants_claims_array CHECK (jsonb_typeof(claims) = 'array'),
	CONSTRAINT grants_dates_ordered CHECK (last_extended_at >= first_granted_at)
);
CREATE INDEX grants_sub_idx ON grants (sub, last_extended_at DESC);
CREATE INDEX grants_client_idx ON grants (client_id, last_extended_at DESC);

-- The first decision of each pending request (BR-015). Only the digest of the
-- identifier of the request is stored (NFR-010). It is only of `sub`.
CREATE TABLE consent_results (
	request_hash text PRIMARY KEY,
	sub text NOT NULL,
	accepted boolean NOT NULL,
	scopes jsonb NOT NULL,
	claims jsonb NOT NULL,
	expires_at timestamptz NOT NULL,
	CONSTRAINT consent_results_hash_format CHECK (request_hash ~ '^[0-9a-f]{64}$')
);
CREATE INDEX consent_results_expires_idx ON consent_results (expires_at);

-- FR-043: a notice is applied once.
CREATE TABLE applied_notices (
	source text NOT NULL,
	notice_id text NOT NULL,
	applied_at timestamptz NOT NULL,
	PRIMARY KEY (source, notice_id)
);
"#;

const DOWN: &str = "DROP TABLE applied_notices; DROP TABLE consent_results; DROP TABLE grants;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
