//! Auditoría append-only del ciclo de vida (FR-035, FR-037, US-013, BR-010).
//!
//! Nunca contiene material privado: solo tipo, `kid`, `alg`, instante y
//! actor. Sin clave foránea hacia `keys`: la auditoría se conserva
//! indefinidamente y no debe depender de la fila de la clave.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	kid text NOT NULL,
	alg text NOT NULL,
	occurred_at timestamptz NOT NULL,
	actor_kind text NOT NULL,
	actor_administrator_id text,
	CONSTRAINT audit_events_event_type_valid CHECK (event_type IN (
		'key_generated',
		'key_published',
		'key_activated',
		'key_retired',
		'key_expired',
		'key_revoked',
		'key_discarded',
		'rotation_failed',
		'disabled_by_limit'
	)),
	CONSTRAINT audit_events_kid_format CHECK (kid ~ '^[A-Za-z0-9_-]{43}$'),
	CONSTRAINT audit_events_alg_valid
		CHECK (alg IN ('RS256', 'ES256', 'EdDSA', 'RSA-OAEP', 'RSA-OAEP-256')),
	CONSTRAINT audit_events_actor_kind_valid
		CHECK (actor_kind IN ('rotation_scheduler', 'administrator')),
	-- El actor lleva identificador si y solo si es un administrador.
	CONSTRAINT audit_events_actor_administrator_consistent
		CHECK ((actor_kind = 'administrator') = (actor_administrator_id IS NOT NULL))
);

-- La consulta ordena por instante y, a igual instante, por inserción.
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at, id);
CREATE INDEX audit_events_kid_idx ON audit_events (kid);

-- BR-010: los eventos se conservan indefinidamente. Además de que el puerto
-- solo permite añadir, la base rechaza cualquier UPDATE, DELETE o TRUNCATE.
CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events es append-only (BR-010): % rechazado', TG_OP
		USING ERRCODE = 'integrity_constraint_violation';
END;
$fn$;

CREATE TRIGGER audit_events_reject_update_delete
	BEFORE UPDATE OR DELETE ON audit_events
	FOR EACH ROW EXECUTE FUNCTION audit_events_reject_change();

CREATE TRIGGER audit_events_reject_truncate
	BEFORE TRUNCATE ON audit_events
	FOR EACH STATEMENT EXECUTE FUNCTION audit_events_reject_change();
"#;

const DOWN: &str = "DROP TABLE audit_events; DROP FUNCTION audit_events_reject_change();";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
