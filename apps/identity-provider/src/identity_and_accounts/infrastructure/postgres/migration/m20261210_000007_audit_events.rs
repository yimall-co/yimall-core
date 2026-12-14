//! Auditoría local de cuentas (US-022, FR-073, FR-074, FR-105, BR-025,
//! NFR-013).
//!
//! Se conserva **indefinidamente**, también tras borrar la cuenta: no hay
//! columna de expiración, índice parcial por antigüedad ni rutina de purga, y
//! **no hay clave foránea** hacia `accounts` (la fila sobrevive a la cuenta).
//! Es inmutable: un trigger rechaza `UPDATE`, `DELETE` y `TRUNCATE`.
//!
//! Solo guarda el tipo, el `sub` afectado, quien actúa, la IP, el navegador y
//! el instante: ni correo, ni nombre, ni teléfono, ni credenciales, ni
//! códigos. IP y navegador `NULL` significan «ausentes» (FR-105). Los
//! eventos publicados llevan el identificador de su mensaje del *outbox*
//! (`source_event_id`); la consulta del propio administrador no se publica.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	-- `sub` afectado: obligatorio salvo en la consulta del administrador
	-- sin filtro por `sub`.
	subject text,
	actor_kind text NOT NULL,
	-- `NULL` solo para el actor `system` (proceso programado).
	actor_value text,
	-- Ausentes (`NULL`) cuando no los pasó quien llama (FR-105).
	ip text,
	user_agent text,
	occurred_at timestamptz NOT NULL,
	-- Identificador del evento en el outbox (FR-107).
	source_event_id text,
	CONSTRAINT audit_events_source_event_id_unique UNIQUE (source_event_id),
	CONSTRAINT audit_events_type_valid CHECK (event_type IN (
		'account_registered', 'email_verified', 'registration_code_sent',
		'registration_code_failed', 'second_factor_enrolled', 'second_factor_confirmed',
		'backup_codes_generated', 'backup_code_used', 'totp_verified', 'totp_rejected',
		'credentials_verified', 'credentials_rejected', 'account_queried',
		'audit_queried'
	)),
	CONSTRAINT audit_events_subject_required CHECK (
		event_type = 'audit_queried' OR subject IS NOT NULL
	),
	CONSTRAINT audit_events_subject_format CHECK (
		subject IS NULL
		OR subject ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT audit_events_actor_shape CHECK (
		(actor_kind = 'system' AND actor_value IS NULL)
		OR (
			actor_kind IN ('account', 'administrator', 'context')
			AND actor_value IS NOT NULL
			AND length(actor_value) BETWEEN 1 AND 128
			AND actor_value !~ '[[:cntrl:]]'
		)
	),
	-- La consulta de la auditoría la hace un administrador.
	CONSTRAINT audit_events_query_actor CHECK (
		event_type <> 'audit_queried' OR actor_kind = 'administrator'
	),
	CONSTRAINT audit_events_ip_format CHECK (ip IS NULL OR length(ip) BETWEEN 2 AND 45),
	CONSTRAINT audit_events_user_agent_format CHECK (
		user_agent IS NULL
		OR (char_length(user_agent) BETWEEN 1 AND 256 AND user_agent !~ '[[:cntrl:]]')
	),
	CONSTRAINT audit_events_source_event_id_format CHECK (
		source_event_id IS NULL
		OR source_event_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	-- La consulta del administrador no se publica: no tiene mensaje.
	CONSTRAINT audit_events_query_not_published CHECK (
		event_type <> 'audit_queried' OR source_event_id IS NULL
	)
);

-- La consulta ordena por instante y, a igual instante, por registro, de más
-- reciente a más antiguo (FR-080); y filtra por `sub`, tipo e IP.
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at DESC, id DESC);
CREATE INDEX audit_events_subject_idx ON audit_events (subject, occurred_at DESC, id DESC)
	WHERE subject IS NOT NULL;
CREATE INDEX audit_events_type_idx ON audit_events (event_type, occurred_at DESC, id DESC);
CREATE INDEX audit_events_ip_idx ON audit_events (ip, occurred_at DESC, id DESC)
	WHERE ip IS NOT NULL;

-- BR-025 y NFR-013: inmutable y permanente. Además de que los puertos solo
-- insertan, la base rechaza UPDATE, DELETE y TRUNCATE.
CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events es inmutable y permanente (NFR-013): % rechazado', TG_OP
		USING ERRCODE = 'integrity_constraint_violation';
END;
$fn$;

CREATE TRIGGER audit_events_reject_update
	BEFORE UPDATE ON audit_events
	FOR EACH ROW EXECUTE FUNCTION audit_events_reject_change();
CREATE TRIGGER audit_events_reject_delete
	BEFORE DELETE ON audit_events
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
