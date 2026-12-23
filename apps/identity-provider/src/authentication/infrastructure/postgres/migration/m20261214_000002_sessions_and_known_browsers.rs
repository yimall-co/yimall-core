//! Sessions and known browsers (US-006 base, section 12 of the SPEC).
//!
//! - `sessions`: only the SHA-256 of the cookie value and of the browser id is
//!   stored, never the values (NFR-005, NFR-007). `acr` and `amr` are tied by a
//!   `CHECK` (BR-005). `closed_at` and `close_cause` are both set or both null.
//!   `expires_at` is the effective limit (earlier of the idle and the absolute
//!   one) written by the domain on every save; it serves to purge expired
//!   sessions (FR-051). `ip` and `user_agent` are personal data that go away
//!   with the row (BR-020). No foreign key: the `sub` belongs to
//!   `identity-and-accounts`.
//! - Unique indexes: the cookie hash, and one open session per account and
//!   browser (FR-047).
//! - `known_browsers`: one row per (`sub`, browser), renewed only by an
//!   authentication with credentials (BR-016, BR-029).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE sessions (
	sid text PRIMARY KEY,
	cookie_hash text NOT NULL,
	sub text NOT NULL,
	acr text NOT NULL,
	amr text NOT NULL,
	browser_id_hash text NOT NULL,
	remember boolean NOT NULL,
	auth_time timestamptz NOT NULL,
	created_at timestamptz NOT NULL,
	last_seen_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	ip text,
	user_agent text,
	closed_at timestamptz,
	close_cause text,
	CONSTRAINT sessions_sid_format CHECK (sid ~ '^[A-Za-z0-9_-]{43}$'),
	CONSTRAINT sessions_cookie_hash_format CHECK (cookie_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT sessions_browser_hash_format CHECK (browser_id_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT sessions_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT sessions_acr_valid CHECK (acr IN ('pwd', 'mfa')),
	-- BR-005: the amr list always goes with its acr.
	CONSTRAINT sessions_amr_matches_acr CHECK (
		(acr = 'pwd' AND amr = 'pwd') OR (acr = 'mfa' AND amr = 'pwd,otp,mfa')
	),
	CONSTRAINT sessions_instants_ordered CHECK (
		last_seen_at >= created_at AND auth_time >= created_at AND expires_at >= created_at
	),
	CONSTRAINT sessions_ip_length CHECK (ip IS NULL OR length(ip) BETWEEN 2 AND 45),
	CONSTRAINT sessions_user_agent_clean CHECK (
		user_agent IS NULL
		OR (char_length(user_agent) BETWEEN 1 AND 256 AND user_agent !~ '[[:cntrl:]]')
	),
	CONSTRAINT sessions_close_cause_valid CHECK (
		close_cause IS NULL OR close_cause IN (
			'logout', 'account_removal', 'password_recovery', 'password_change', 'expiration'
		)
	),
	-- Both or neither: a closed session always carries its cause.
	CONSTRAINT sessions_closed_with_cause CHECK (
		(closed_at IS NULL AND close_cause IS NULL)
		OR (closed_at IS NOT NULL AND close_cause IS NOT NULL AND closed_at >= created_at)
	)
);

-- FR-047: the cookie value identifies one session.
CREATE UNIQUE INDEX sessions_cookie_hash_key ON sessions (cookie_hash);
-- FR-047: one open session per account and browser.
CREATE UNIQUE INDEX sessions_open_account_browser_key ON sessions (sub, browser_id_hash)
	WHERE closed_at IS NULL;
-- BR-007: the sessions of a browser.
CREATE INDEX sessions_browser_idx ON sessions (browser_id_hash) WHERE closed_at IS NULL;
-- Account removal and password change close every session of the account.
CREATE INDEX sessions_sub_idx ON sessions (sub) WHERE closed_at IS NULL;
-- FR-051: purge of the expired.
CREATE INDEX sessions_expires_idx ON sessions (expires_at) WHERE closed_at IS NULL;

CREATE TABLE known_browsers (
	sub text NOT NULL,
	browser_id_hash text NOT NULL,
	last_authenticated_at timestamptz NOT NULL,
	PRIMARY KEY (sub, browser_id_hash),
	CONSTRAINT known_browsers_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT known_browsers_browser_hash_format CHECK (browser_id_hash ~ '^[0-9a-f]{64}$')
);

-- Section 12: records are deleted 90 days after the last authentication.
CREATE INDEX known_browsers_authenticated_idx ON known_browsers (last_authenticated_at);
"#;

const DOWN: &str = "DROP TABLE known_browsers; DROP TABLE sessions;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
