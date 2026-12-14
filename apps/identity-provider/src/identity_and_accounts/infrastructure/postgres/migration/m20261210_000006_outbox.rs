//! Transactional Outbox del contexto (ADR-004, FR-107, BR-033).
//!
//! Tres tablas en el esquema propio, sin `FOREIGN KEY` hacia otros esquemas:
//!
//! - `outbox`: eventos pendientes. `seq` fija el orden de inserción (el de
//!   entrega dentro de un agregado); `event_id` es el identificador único del
//!   evento de origen que los suscriptores usan para descartar duplicados.
//! - `outbox_confirmations`: lo que cada suscriptor resolvió (`delivered` o
//!   `set_aside`). Cuando la fila del *outbox* se elimina, sus confirmaciones
//!   se eliminan con ella (clave foránea **dentro** del mismo esquema).
//! - `outbox_failed_events`: eventos apartados por error permanente de un
//!   suscriptor, con su motivo; se conservan.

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

-- Cabeza de agregado: el primer pendiente de cada (tipo, id) por orden.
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
