//! Auditoría propia del servicio de seguridad (US-022, FR-068, FR-069,
//! BR-019, NFR-007).
//!
//! Se conserva **indefinidamente**: no hay columna de expiración, índice
//! parcial por antigüedad ni rutina de purga. Es inmutable: un trigger
//! rechaza `UPDATE`, `DELETE` y `TRUNCATE`. Sin claves foráneas (ni hacia
//! alertas): la auditoría es autónoma y no depende de que otra tabla
//! conserve su fila. No guarda secretos ni valores de tokens: solo el tipo, el
//! instante, el actor cuando lo hay y los identificadores del objeto.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	occurred_at timestamptz NOT NULL,
	-- Actor: ausente (NULL ambos) cuando decidió el propio servicio.
	actor_kind text,
	actor_value text,
	-- Identificadores del objeto afectado (FR-069); según el tipo.
	alert_id text,
	ip text,
	client_id text,
	jti text,
	CONSTRAINT audit_events_type_valid CHECK (event_type IN (
		'alert_created', 'webhook_failed', 'webhook_confirmed',
		'ip_blocked', 'ip_unblocked', 'ip_block_expired',
		'stream_created', 'stream_updated', 'stream_deleted', 'stream_paused',
		'stream_resumed', 'stream_disabled', 'stream_verified',
		'set_delivered', 'set_acknowledged', 'set_discarded_push_window',
		'set_discarded_poll_window', 'set_discarded_stream_not_enabled',
		'set_discarded_emission_exhausted', 'set_receiver_error',
		'audit_queried'
	)),
	CONSTRAINT audit_events_actor_shape CHECK (
		(actor_kind IS NULL AND actor_value IS NULL)
		OR (
			actor_kind IS NOT NULL AND actor_value IS NOT NULL
			AND actor_kind IN ('client', 'administrator', 'context')
			AND length(actor_value) BETWEEN 1 AND 128
			AND actor_value !~ '[[:cntrl:]]'
		)
	),
	-- Cada tipo lleva los identificadores de su objeto y ninguno ajeno; el
	-- bloqueo automático admite además la alerta que lo originó.
	CONSTRAINT audit_events_object_shape CHECK (
		(
			event_type IN ('alert_created', 'webhook_failed', 'webhook_confirmed')
			AND alert_id IS NOT NULL AND ip IS NULL AND client_id IS NULL AND jti IS NULL
		) OR (
			event_type = 'ip_blocked'
			AND ip IS NOT NULL AND client_id IS NULL AND jti IS NULL
		) OR (
			event_type IN ('ip_unblocked', 'ip_block_expired')
			AND ip IS NOT NULL AND alert_id IS NULL AND client_id IS NULL AND jti IS NULL
		) OR (
			event_type IN (
				'stream_created', 'stream_updated', 'stream_deleted', 'stream_paused',
				'stream_resumed', 'stream_disabled', 'stream_verified'
			)
			AND client_id IS NOT NULL AND alert_id IS NULL AND ip IS NULL AND jti IS NULL
		) OR (
			event_type IN (
				'set_delivered', 'set_acknowledged', 'set_discarded_push_window',
				'set_discarded_poll_window', 'set_discarded_stream_not_enabled',
				'set_discarded_emission_exhausted', 'set_receiver_error'
			)
			AND client_id IS NOT NULL AND jti IS NOT NULL AND alert_id IS NULL AND ip IS NULL
		) OR (
			event_type = 'audit_queried'
			AND alert_id IS NULL AND ip IS NULL AND client_id IS NULL AND jti IS NULL
		)
	),
	-- FR-086: la consulta de la auditoría lleva al administrador como actor.
	CONSTRAINT audit_events_query_actor CHECK (
		event_type <> 'audit_queried'
		OR (actor_kind IS NOT NULL AND actor_kind = 'administrator')
	),
	CONSTRAINT audit_events_alert_id_format CHECK (
		alert_id IS NULL
		OR alert_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT audit_events_text_ids_format CHECK (
		(client_id IS NULL OR (length(client_id) BETWEEN 1 AND 128 AND client_id !~ '\s'))
		AND (jti IS NULL OR (length(jti) BETWEEN 1 AND 128 AND jti !~ '\s'))
		AND (ip IS NULL OR length(ip) BETWEEN 2 AND 45)
	)
);

-- La consulta ordena por instante y, a igual instante, por registro, de más
-- reciente a más antiguo (FR-085); y filtra por tipo, cliente e IP.
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at DESC, id DESC);
CREATE INDEX audit_events_type_idx ON audit_events (event_type, occurred_at DESC, id DESC);
CREATE INDEX audit_events_client_idx ON audit_events (client_id, occurred_at DESC, id DESC)
	WHERE client_id IS NOT NULL;
CREATE INDEX audit_events_ip_idx ON audit_events (ip, occurred_at DESC, id DESC)
	WHERE ip IS NOT NULL;

-- BR-019 y NFR-007: inmutable y permanente. Además de que los puertos solo
-- insertan, la base rechaza UPDATE, DELETE y TRUNCATE.
CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events es inmutable y permanente (NFR-007): % rechazado', TG_OP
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
