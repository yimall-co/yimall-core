//! Token records, kept indefinitely (BR-023). Refresh tokens are stored only
//! as digests, one row per token ever issued, with one current per family.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE access_tokens (
	jti text COLLATE "C" PRIMARY KEY,
	client_id text COLLATE "C" NOT NULL,
	-- `NULL` with client_credentials: the subject is the client.
	sub text,
	scopes text NOT NULL,
	audience jsonb NOT NULL,
	code_hash text,
	family_id text,
	auth_time timestamptz,
	acr text CHECK (acr IN ('pwd', 'mfa')),
	amr jsonb,
	sid text,
	claims jsonb NOT NULL,
	id_token_jti text,
	issued_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	revocation_cause text,
	revocation_account_state text,
	revoked_at timestamptz,
	CONSTRAINT access_tokens_user CHECK (
		(sub IS NULL) = (auth_time IS NULL) AND (sub IS NULL) = (acr IS NULL)
		AND (sub IS NULL) = (amr IS NULL) AND (sub IS NULL) = (sid IS NULL)
	),
	CONSTRAINT access_tokens_revocation
		CHECK ((revocation_cause IS NULL) = (revoked_at IS NULL))
);
CREATE INDEX access_tokens_client_idx ON access_tokens (client_id, expires_at)
	WHERE revoked_at IS NULL;
CREATE INDEX access_tokens_sub_idx ON access_tokens (sub, expires_at)
	WHERE revoked_at IS NULL;
CREATE INDEX access_tokens_sid_idx ON access_tokens (sid) WHERE revoked_at IS NULL;
CREATE INDEX access_tokens_code_idx ON access_tokens (code_hash) WHERE revoked_at IS NULL;
CREATE INDEX access_tokens_family_idx ON access_tokens (family_id) WHERE revoked_at IS NULL;

CREATE TABLE refresh_families (
	id text COLLATE "C" PRIMARY KEY,
	client_id text COLLATE "C" NOT NULL,
	scopes text NOT NULL,
	resources jsonb NOT NULL,
	claims jsonb NOT NULL,
	sub text NOT NULL,
	auth_time timestamptz NOT NULL,
	acr text NOT NULL CHECK (acr IN ('pwd', 'mfa')),
	amr jsonb NOT NULL,
	sid text NOT NULL,
	code_hash text NOT NULL,
	created_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	revocation_cause text,
	revocation_account_state text,
	revoked_at timestamptz,
	CONSTRAINT refresh_families_revocation
		CHECK ((revocation_cause IS NULL) = (revoked_at IS NULL))
);
CREATE INDEX refresh_families_client_idx ON refresh_families (client_id, expires_at)
	WHERE revoked_at IS NULL;
CREATE INDEX refresh_families_sub_idx ON refresh_families (sub, expires_at)
	WHERE revoked_at IS NULL;
CREATE INDEX refresh_families_sid_idx ON refresh_families (sid) WHERE revoked_at IS NULL;
CREATE INDEX refresh_families_code_idx ON refresh_families (code_hash)
	WHERE revoked_at IS NULL;

CREATE TABLE refresh_tokens (
	token_hash text PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
	family_id text COLLATE "C" NOT NULL REFERENCES refresh_families (id),
	current boolean NOT NULL
);
CREATE UNIQUE INDEX refresh_tokens_one_current ON refresh_tokens (family_id) WHERE current;
"#;

const DOWN: &str =
	"DROP TABLE refresh_tokens; DROP TABLE refresh_families; DROP TABLE access_tokens;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
