//! Auditoría append-only (FR-087..FR-089, NFR-003, NFR-005).
//!
//! Nunca contiene secretos ni hashes: solo tipo, instante, actor y sujeto.
//! No hay clave foránea hacia `clients`: la auditoría se conserva aunque el
//! cliente cambie de estado (BR-010) y no debe depender de él.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	occurred_at timestamptz NOT NULL,
	actor_kind text NOT NULL,
	actor_client_id text,
	subject_kind text NOT NULL,
	subject_id text NOT NULL,
	CONSTRAINT audit_events_event_type_valid CHECK (event_type IN (
		'client_registered',
		'client_metadata_updated',
		'client_deleted',
		'client_suspended',
		'client_reactivated',
		'client_revoked',
		'client_promoted',
		'client_demoted',
		'client_secret_rotated',
		'initial_access_token_issued',
		'initial_access_token_used',
		'initial_access_token_revoked'
	)),
	CONSTRAINT audit_events_actor_kind_valid
		CHECK (actor_kind IN ('administrator', 'client', 'integrator')),
	-- El actor lleva client_id si y solo si es un cliente.
	CONSTRAINT audit_events_actor_client_id_consistent
		CHECK ((actor_kind = 'client') = (actor_client_id IS NOT NULL)),
	CONSTRAINT audit_events_subject_kind_valid
		CHECK (subject_kind IN ('client', 'initial_access_token'))
);

-- La consulta de auditoría ordena por instante y, a igual instante, por
-- inserción (D-17).
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at, id);

-- NFR-005: los eventos se conservan indefinidamente. Además de que el puerto
-- solo permite añadir, la base rechaza cualquier UPDATE, DELETE o TRUNCATE.
CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events es append-only (NFR-005): % rechazado', TG_OP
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
