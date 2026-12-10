//! Índice por la clave de correlación de la carga (`correlation_id`, clave
//! provisional de primer nivel, decisión 13): `credential-change` busca la
//! revocación de `authorization` «cambio de contraseña» del mismo cambio
//! (FR-053). Solo crea un índice: la tabla sigue siendo inmutable.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE INDEX central_events_correlation_idx
	ON central_events ((payload ->> 'correlation_id'))
	WHERE payload ->> 'correlation_id' IS NOT NULL;
"#;

const DOWN: &str = "DROP INDEX central_events_correlation_idx;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
