//! Copia central de eventos de seguridad (FR-001, FR-002, FR-004, FR-005,
//! BR-002).
//!
//! Sin clave foránea hacia otros esquemas. `source_event_id` único hace la
//! ingesta idempotente (FR-002); un trigger rechaza todo `UPDATE` y
//! `TRUNCATE` (FR-004). El `DELETE` queda permitido: es la retención de 90
//! días (FR-005).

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

const UP: &str = r#"
CREATE TABLE central_events (
	id bigserial PRIMARY KEY,
	-- Identificador del evento en el outbox del contexto de origen (UUID v4).
	source_event_id text NOT NULL,
	source_context text NOT NULL,
	-- Tipo literal tal como lo publica el origen (decisión 5).
	event_type text NOT NULL,
	sub text,
	client_id text,
	ip text,
	occurred_at timestamptz NOT NULL,
	-- Instante en que se guardó la copia: de aquí cuentan los 90 días.
	stored_at timestamptz NOT NULL,
	-- Carga del evento de origen, opaca para este contexto.
	payload jsonb NOT NULL,
	CONSTRAINT central_events_source_event_id_unique UNIQUE (source_event_id),
	CONSTRAINT central_events_source_event_id_format CHECK (
		source_event_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT central_events_source_context_valid CHECK (source_context IN (
		'client-registry',
		'identity-and-accounts',
		'authentication',
		'authorization',
		'consent-and-grants',
		'key-management'
	)),
	CONSTRAINT central_events_event_type_format
		CHECK (event_type ~ '^[A-Za-z0-9_.:-]{1,100}$'),
	CONSTRAINT central_events_sub_format CHECK (
		sub IS NULL OR sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT central_events_client_id_format
		CHECK (client_id IS NULL OR (length(client_id) BETWEEN 1 AND 128 AND client_id !~ '\s'))
);

-- La consulta unificada ordena por instante y, a igual instante, por
-- inserción, de más reciente a más antiguo (FR-006).
CREATE INDEX central_events_occurred_at_idx ON central_events (occurred_at DESC, id DESC);
CREATE INDEX central_events_sub_idx ON central_events (sub, occurred_at DESC) WHERE sub IS NOT NULL;
CREATE INDEX central_events_client_id_idx
	ON central_events (client_id, occurred_at DESC) WHERE client_id IS NOT NULL;
CREATE INDEX central_events_source_context_idx ON central_events (source_context, occurred_at DESC);
CREATE INDEX central_events_event_type_idx ON central_events (event_type, occurred_at DESC);
-- La retención borra por instante de guardado (FR-005).
CREATE INDEX central_events_stored_at_idx ON central_events (stored_at);

-- FR-004: la copia es inmutable. Además de que el puerto solo inserta y
-- purga, la base rechaza cualquier UPDATE o TRUNCATE.
CREATE FUNCTION central_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'central_events es inmutable (FR-004): % rechazado', TG_OP
		USING ERRCODE = 'integrity_constraint_violation';
END;
$fn$;

CREATE TRIGGER central_events_reject_update
	BEFORE UPDATE ON central_events
	FOR EACH ROW EXECUTE FUNCTION central_events_reject_change();

CREATE TRIGGER central_events_reject_truncate
	BEFORE TRUNCATE ON central_events
	FOR EACH STATEMENT EXECUTE FUNCTION central_events_reject_change();
"#;

const DOWN: &str = "DROP TABLE central_events; DROP FUNCTION central_events_reject_change();";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, ENSURE_SCHEMA).await?;
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
