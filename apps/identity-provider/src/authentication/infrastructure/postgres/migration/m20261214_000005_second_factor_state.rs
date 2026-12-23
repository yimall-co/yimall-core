//! State of the second factor and of the factor enrollment (US-004, US-005,
//! section 12 "Código por correo", BR-008, BR-029).
//!
//! - `pending_logins`: a login that passed the password and waits for its
//!   second factor or its enrollment. Only the SHA-256 of the handle is stored
//!   (NFR-005, NFR-007); the identifier only as its SHA-256. It is deleted when
//!   it leads to an authentication (single use). The SPEC does not describe
//!   this state: it is the provisional minimum that carries the verified `sub`
//!   between the steps.
//! - `email_codes`: the live one-time code of an account, one row per account
//!   (a new code replaces the previous one, FR-031). Only its hash is stored.
//!   `attempts` is the count of failed attempts (the fifth kills the code).
//! - `email_code_sends`: one row per send, whatever its purpose, so the limit of
//!   3 sends per 15 minutes per account is shared (BR-029).
//! - No foreign keys: the `sub` belongs to `identity-and-accounts`.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE pending_logins (
	handle_hash text PRIMARY KEY,
	request_id text NOT NULL,
	sub text NOT NULL,
	identifier_hash text NOT NULL,
	browser_id_hash text NOT NULL,
	remember boolean NOT NULL,
	close_sid text,
	step text NOT NULL,
	created_at timestamptz NOT NULL,
	CONSTRAINT pending_logins_handle_format CHECK (handle_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT pending_logins_request_format CHECK (
		request_id ~ '^[A-Za-z0-9._~-]{1,128}$'
	),
	CONSTRAINT pending_logins_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT pending_logins_identifier_format CHECK (identifier_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT pending_logins_browser_format CHECK (browser_id_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT pending_logins_close_sid_format CHECK (
		close_sid IS NULL OR close_sid ~ '^[A-Za-z0-9_-]{43}$'
	),
	CONSTRAINT pending_logins_step_valid CHECK (step IN ('second_factor', 'enrollment'))
);

-- Purge of the expired.
CREATE INDEX pending_logins_created_idx ON pending_logins (created_at);

CREATE TABLE email_codes (
	sub text PRIMARY KEY,
	purpose text NOT NULL,
	code_hash text NOT NULL,
	issued_at timestamptz NOT NULL,
	attempts integer NOT NULL DEFAULT 0,
	CONSTRAINT email_codes_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT email_codes_purpose_valid CHECK (
		purpose IN ('second_factor', 'enrollment', 'recovery')
	),
	CONSTRAINT email_codes_hash_size CHECK (char_length(code_hash) BETWEEN 1 AND 512),
	CONSTRAINT email_codes_attempts_range CHECK (attempts BETWEEN 0 AND 5)
);

-- Section 12: codes are deleted after use, invalidation or expiry.
CREATE INDEX email_codes_issued_idx ON email_codes (issued_at);

CREATE TABLE email_code_sends (
	id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
	sub text NOT NULL,
	sent_at timestamptz NOT NULL,
	CONSTRAINT email_code_sends_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	)
);

-- Counting the window of one account, and the purge by age.
CREATE INDEX email_code_sends_sub_idx ON email_code_sends (sub, sent_at);
CREATE INDEX email_code_sends_sent_idx ON email_code_sends (sent_at);
"#;

const DOWN: &str =
	"DROP TABLE email_code_sends; DROP TABLE email_codes; DROP TABLE pending_logins;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
