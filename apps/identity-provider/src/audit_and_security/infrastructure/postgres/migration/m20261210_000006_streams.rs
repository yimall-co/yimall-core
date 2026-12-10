//! Streams SSF (FR-038 a FR-048, FR-063 a FR-067, FR-072, BR-012, BR-027).
//!
//! Un stream por cliente: `client_id` único. Los eventos pedidos van como un
//! arreglo JSON de textos (`jsonb`). El estado previo a la suspensión
//! (`suspended_from`, FR-072) y la marca de «deshabilitado por el
//! administrador» (FR-071) se guardan junto al estado. Las restricciones
//! reflejan las invariantes del agregado; en los `CHECK` sobre columnas que
//! admiten `NULL` se compara con `IS NOT NULL` para que un `NULL` no pase.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE streams (
	id bigserial PRIMARY KEY,
	client_id text NOT NULL,
	delivery_method text NOT NULL,
	-- Solo push: endpoint HTTPS del receptor.
	endpoint_url text,
	-- Arreglo JSON de textos (URI de tipo de evento).
	events_requested jsonb NOT NULL,
	status text NOT NULL,
	-- El administrador lo deshabilitó: solo el borrado lo levanta (FR-071).
	disabled_by_admin boolean NOT NULL DEFAULT false,
	-- Estado previo a la suspensión del cliente (FR-072); no nulo mientras
	-- el stream está pausado por esa causa.
	suspended_from text,
	created_at timestamptz NOT NULL,
	updated_at timestamptz NOT NULL,
	-- BR-012: un stream por `client_id`.
	CONSTRAINT streams_client_id_unique UNIQUE (client_id),
	CONSTRAINT streams_client_id_shape CHECK (
		char_length(client_id) BETWEEN 1 AND 128 AND client_id !~ '[[:space:][:cntrl:]]'
	),
	CONSTRAINT streams_method_values CHECK (delivery_method IN ('push', 'poll')),
	-- push exige endpoint HTTPS; poll no guarda ninguno.
	CONSTRAINT streams_endpoint_shape CHECK (
		(delivery_method = 'push' AND endpoint_url IS NOT NULL AND endpoint_url LIKE 'https://%')
		OR (delivery_method = 'poll' AND endpoint_url IS NULL)
	),
	CONSTRAINT streams_events_is_nonempty_array CHECK (
		jsonb_typeof(events_requested) = 'array' AND jsonb_array_length(events_requested) > 0
	),
	CONSTRAINT streams_status_values CHECK (status IN ('enabled', 'paused', 'disabled')),
	CONSTRAINT streams_suspended_from_values CHECK (
		suspended_from IS NULL OR suspended_from IN ('enabled', 'paused', 'disabled')
	),
	-- Pausado por suspensión: nunca `enabled`; `disabled` solo si lo
	-- deshabilitó el administrador durante la suspensión.
	CONSTRAINT streams_suspension_shape CHECK (
		suspended_from IS NULL
		OR status = 'paused'
		OR (status = 'disabled' AND disabled_by_admin)
	),
	-- La marca del administrador exige `disabled` o una suspensión que la
	-- recuerde.
	CONSTRAINT streams_admin_flag_shape CHECK (
		NOT disabled_by_admin OR status = 'disabled' OR suspended_from IS NOT NULL
	),
	CONSTRAINT streams_updated_not_before_created CHECK (updated_at >= created_at)
);
"#;

const DOWN: &str = "DROP TABLE streams;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
