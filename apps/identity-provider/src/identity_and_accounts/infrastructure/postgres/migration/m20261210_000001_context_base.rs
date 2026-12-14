//! Base del contexto: fija y comprueba el esquema propio (ADR-002).
//!
//! No crea tablas de negocio: las cuentas y sus verificaciones van en las
//! migraciones siguientes, con sus restricciones (`CHECK … IS NOT NULL`
//! por columna obligatoria, índices únicos, sin claves foráneas entre
//! esquemas).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Crea el esquema del `search_path` si no existe (idempotente) y se niega a
/// continuar si las tablas fueran a caer en `public` (ADR-002). El rol SQL y
/// sus privilegios **no** se crean aquí: son de operación.
const ENSURE_SCHEMA: &str = r#"
DO $$
DECLARE
	target text := btrim(split_part(current_setting('search_path'), ',', 1), '" ');
BEGIN
	IF target = '' OR target = 'public' OR target LIKE '$%' THEN
		RAISE EXCEPTION 'el search_path debe apuntar al esquema del contexto, no a public'
			USING ERRCODE = 'invalid_schema_name';
	END IF;
	-- `CREATE SCHEMA` exige CREATE sobre la base incluso con IF NOT EXISTS y el
	-- esquema ya presente: solo se intenta si falta.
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
		// No hay nada que deshacer: el esquema es de operación.
		Ok(())
	}
}
