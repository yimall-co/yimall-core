//! Base of the context: fixes and checks the own schema (ADR-002).
//!
//! It creates no business tables: sessions and known browsers go in the next
//! migration, with their constraints (`CHECK ... IS NOT NULL` correlating the
//! optional columns, unique indexes, no foreign keys between schemas).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Creates the schema of the `search_path` if missing (idempotent) and refuses
/// to continue if the tables would land in `public` (ADR-002). The SQL role and
/// its privileges are **not** created here: they belong to operations.
const ENSURE_SCHEMA: &str = r#"
DO $$
DECLARE
	target text := btrim(split_part(current_setting('search_path'), ',', 1), '" ');
BEGIN
	IF target = '' OR target = 'public' OR target LIKE '$%' THEN
		RAISE EXCEPTION 'the search_path must point to the context schema, not to public'
			USING ERRCODE = 'invalid_schema_name';
	END IF;
	-- `CREATE SCHEMA` requires CREATE on the database even with IF NOT EXISTS
	-- and the schema already present: only attempted if it is missing.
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
