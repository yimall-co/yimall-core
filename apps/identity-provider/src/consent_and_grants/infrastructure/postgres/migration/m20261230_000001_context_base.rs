//! Base of the context: checks the own schema (ADR-002) and creates no table.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Creates the schema of the `search_path` if missing and refuses to go on if
/// the tables would land in `public` (ADR-002).
const ENSURE_SCHEMA: &str = r#"
DO $$
DECLARE
	target text := btrim(split_part(current_setting('search_path'), ',', 1), '" ');
BEGIN
	IF target = '' OR target = 'public' OR target LIKE '$%' THEN
		RAISE EXCEPTION 'search_path must point to the schema of the context, not to public'
			USING ERRCODE = 'invalid_schema_name';
	END IF;
	-- `CREATE SCHEMA` needs CREATE on the database even with IF NOT EXISTS.
	IF NOT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = target) THEN
		EXECUTE format('CREATE SCHEMA IF NOT EXISTS %I', target);
	END IF;
END;
$$;
"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, ENSURE_SCHEMA).await
	}

	async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
		// Nothing to undo: the schema belongs to operations.
		Ok(())
	}
}
