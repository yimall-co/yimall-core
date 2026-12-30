//! Transactional Outbox of the context (ADR-004, FR-054, BR-017): pending
//! events (`seq` is the delivery order within an aggregate), what each
//! subscriber resolved, and the events set aside after a permanent error.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE outbox (
	seq bigserial PRIMARY KEY,
	event_id text NOT NULL,
	schema_version smallint NOT NULL,
	event_type text NOT NULL,
	aggregate_type text NOT NULL,
	aggregate_id text NOT NULL,
	payload jsonb NOT NULL,
	occurred_at timestamptz NOT NULL,
	created_at timestamptz NOT NULL DEFAULT now(),
	CONSTRAINT outbox_event_id_unique UNIQUE (event_id),
	CONSTRAINT outbox_schema_version_positive CHECK (schema_version >= 1),
	CONSTRAINT outbox_event_id_format CHECK (
		event_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	)
);

-- Aggregate head: the oldest pending event of each (type, id).
CREATE INDEX outbox_aggregate_idx ON outbox (aggregate_type, aggregate_id, seq);

CREATE TABLE outbox_confirmations (
	event_id text NOT NULL REFERENCES outbox (event_id) ON DELETE CASCADE,
	subscriber text NOT NULL,
	outcome text NOT NULL,
	confirmed_at timestamptz NOT NULL,
	PRIMARY KEY (event_id, subscriber),
	CONSTRAINT outbox_confirmations_outcome_valid
		CHECK (outcome IN ('delivered', 'set_aside'))
);

CREATE TABLE outbox_failed_events (
	id bigserial PRIMARY KEY,
	event_id text NOT NULL,
	subscriber text NOT NULL,
	schema_version smallint NOT NULL,
	event_type text NOT NULL,
	aggregate_type text NOT NULL,
	aggregate_id text NOT NULL,
	payload jsonb NOT NULL,
	occurred_at timestamptz NOT NULL,
	reason text NOT NULL,
	failed_at timestamptz NOT NULL,
	CONSTRAINT outbox_failed_events_unique UNIQUE (event_id, subscriber)
);
"#;

const DOWN: &str =
	"DROP TABLE outbox_failed_events; DROP TABLE outbox_confirmations; DROP TABLE outbox;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
