//! Idempotencia de los suscriptores del outbox (ADR-004).
//!
//! Un registro por (suscriptor, evento de origen) ya procesado. Se escribe en
//! la misma transacción que sus efectos, en el esquema de este contexto.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE processed_events (
	subscriber text NOT NULL,
	event_id text NOT NULL,
	processed_at timestamptz NOT NULL,
	PRIMARY KEY (subscriber, event_id),
	CONSTRAINT processed_events_event_id_format CHECK (
		event_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	)
);
"#;

const DOWN: &str = "DROP TABLE processed_events;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
