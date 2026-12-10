//! `client_id` guardados por cuenta al pasar a «en borrado» (FR-080,
//! decisión 8): destinatarios de `account-purged` (FR-055) sin consultar a
//! `consent-and-grants`. Un par (`sub`, `client_id`) por fila; se borran al
//! emitir `account-purged`.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE account_client_ids (
	id bigserial PRIMARY KEY,
	sub text NOT NULL,
	client_id text NOT NULL,
	stored_at timestamptz NOT NULL,
	CONSTRAINT account_client_ids_pair_unique UNIQUE (sub, client_id),
	CONSTRAINT account_client_ids_sub_shape CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT account_client_ids_client_id_shape CHECK (
		char_length(client_id) BETWEEN 1 AND 128 AND client_id !~ '[[:space:][:cntrl:]]'
	)
);
"#;

const DOWN: &str = "DROP TABLE account_client_ids;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
