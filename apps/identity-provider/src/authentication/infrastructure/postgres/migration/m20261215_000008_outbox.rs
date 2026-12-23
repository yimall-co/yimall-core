//! Transactional Outbox of the context (ADR-004, FR-106, BR-034).
//!
//! Three tables in the own schema, without `FOREIGN KEY` towards other
//! schemas:
//!
//! - `outbox`: pending events. `seq` fixes the insertion order (the delivery
//!   order inside an aggregate); `event_id` is the unique identifier of the
//!   source event that the subscribers use to discard duplicates.
//! - `outbox_confirmations`: what each subscriber resolved (`delivered` or
//!   `set_aside`). When the row of the outbox is deleted its confirmations go
//!   with it (foreign key **inside** the same schema).
//! - `outbox_failed_events`: events set aside by a permanent error of a
//!   subscriber, with their reason; they are kept.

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

-- Head of an aggregate: the first pending event of each (type, id) in order.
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
