//! Logouts asked by a client and waiting for the confirmation of the user
//! (FR-098 to FR-104). Transient: purged ten minutes after they were opened.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE logout_requests (
	id_hash text PRIMARY KEY CHECK (id_hash ~ '^[0-9a-f]{64}$'),
	browser_hash text NOT NULL CHECK (browser_hash ~ '^[0-9a-f]{64}$'),
	client_id text,
	redirect_uri text,
	state text,
	sub text,
	logout_hint text,
	created_at timestamptz NOT NULL,
	done_at timestamptz,
	completed_at timestamptz,
	CONSTRAINT logout_requests_redirect
		CHECK (redirect_uri IS NULL OR client_id IS NOT NULL)
);
CREATE INDEX logout_requests_created_at_idx ON logout_requests (created_at);
"#;

const DOWN: &str = "DROP TABLE logout_requests;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
