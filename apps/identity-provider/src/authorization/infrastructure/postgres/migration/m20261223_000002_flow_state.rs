//! Transient state of the flows: pending requests, authorization codes, used
//! `client_assertion`s and the failed-attempt counters. Secrets appear only
//! as their SHA-256 digest (NFR-003, NFR-004).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE pending_requests (
	id_hash text PRIMARY KEY CHECK (id_hash ~ '^[0-9a-f]{64}$'),
	browser_hash text NOT NULL CHECK (browser_hash ~ '^[0-9a-f]{64}$'),
	parameters jsonb NOT NULL,
	authentication jsonb NOT NULL,
	created_at timestamptz NOT NULL,
	completed_at timestamptz
);
CREATE INDEX pending_requests_created_at_idx ON pending_requests (created_at);

CREATE TABLE authorization_codes (
	code_hash text PRIMARY KEY CHECK (code_hash ~ '^[0-9a-f]{64}$'),
	client_id text NOT NULL,
	redirect_uri text NOT NULL,
	code_challenge text NOT NULL,
	scopes text NOT NULL,
	resources jsonb NOT NULL,
	nonce text,
	claims jsonb NOT NULL,
	sub text NOT NULL,
	auth_time timestamptz NOT NULL,
	acr text NOT NULL CHECK (acr IN ('pwd', 'mfa')),
	amr jsonb NOT NULL,
	sid text NOT NULL,
	issued_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	redeemed_at timestamptz,
	revocation_cause text,
	revocation_account_state text,
	revoked_at timestamptz,
	CONSTRAINT authorization_codes_revocation
		CHECK ((revocation_cause IS NULL) = (revoked_at IS NULL))
);
-- Bulk revocation and the purge only look at what can still be redeemed.
CREATE INDEX authorization_codes_client_idx ON authorization_codes (client_id)
	WHERE redeemed_at IS NULL;
CREATE INDEX authorization_codes_sub_idx ON authorization_codes (sub)
	WHERE redeemed_at IS NULL;
CREATE INDEX authorization_codes_sid_idx ON authorization_codes (sid)
	WHERE redeemed_at IS NULL;
CREATE INDEX authorization_codes_expiry_idx ON authorization_codes (expires_at)
	WHERE redeemed_at IS NULL;

CREATE TABLE used_assertions (
	client_id text NOT NULL,
	jti_hash text NOT NULL,
	expires_at timestamptz NOT NULL,
	PRIMARY KEY (client_id, jti_hash)
);
CREATE INDEX used_assertions_expiry_idx ON used_assertions (expires_at);

CREATE TABLE token_attempts (
	client_id text NOT NULL,
	ip text NOT NULL,
	failures jsonb NOT NULL,
	blocked_until timestamptz,
	last_failure_at timestamptz,
	PRIMARY KEY (client_id, ip)
);
"#;

const DOWN: &str = "DROP TABLE token_attempts; DROP TABLE used_assertions; DROP TABLE authorization_codes; DROP TABLE pending_requests;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
