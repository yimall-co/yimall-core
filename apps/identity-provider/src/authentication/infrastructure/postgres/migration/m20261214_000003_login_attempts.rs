//! Failed login attempts and blocks per (identifier, IP) pair (US-010, section
//! 12 "Intentos fallidos", BR-011).
//!
//! - `login_failures`: one row per failed attempt, so the 5-minute window is
//!   sliding (BR-029). The identifier is stored only as its SHA-256 (NFR-007).
//! - `login_blocks`: the end of the block of a pair (300 seconds).
//! - Rows are deleted when they leave the window / when the block ends.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE login_failures (
	id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
	identifier_hash text NOT NULL,
	ip text NOT NULL,
	failed_at timestamptz NOT NULL,
	CONSTRAINT login_failures_identifier_format CHECK (identifier_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT login_failures_ip_length CHECK (length(ip) BETWEEN 2 AND 45)
);

-- Counting the window of one pair, and the purge by age.
CREATE INDEX login_failures_pair_idx ON login_failures (identifier_hash, ip, failed_at);
CREATE INDEX login_failures_failed_at_idx ON login_failures (failed_at);

CREATE TABLE login_blocks (
	identifier_hash text NOT NULL,
	ip text NOT NULL,
	blocked_until timestamptz NOT NULL,
	PRIMARY KEY (identifier_hash, ip),
	CONSTRAINT login_blocks_identifier_format CHECK (identifier_hash ~ '^[0-9a-f]{64}$'),
	CONSTRAINT login_blocks_ip_length CHECK (length(ip) BETWEEN 2 AND 45)
);

CREATE INDEX login_blocks_until_idx ON login_blocks (blocked_until);
"#;

const DOWN: &str = "DROP TABLE login_blocks; DROP TABLE login_failures;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
