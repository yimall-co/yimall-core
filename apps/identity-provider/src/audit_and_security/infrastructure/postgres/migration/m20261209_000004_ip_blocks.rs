//! Bloqueos de IP (FR-023 a FR-027, FR-082, BR-009, BR-024).
//!
//! Una fila por tramo de bloqueo: el historial se conserva (FR-026). A lo
//! sumo un tramo **abierto** (sin fin registrado) por IP, garantizado por un
//! índice único parcial. La expiración se deriva del reloj (`expires_at`):
//! un tramo abierto cuya hora pasó ya no está vigente aunque nadie lo haya
//! cerrado; quien bloquea o desbloquea esa IP lo cierra como `expired`.
//!
//! `UPDATE` solo puede reiniciar un tramo vigente (mover `expires_at`) o
//! registrar su fin una vez; `DELETE` y `TRUNCATE` se rechazan.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE ip_blocks (
	id bigserial PRIMARY KEY,
	-- Id opaco del bloqueo (UUID en minúsculas).
	block_id text NOT NULL,
	ip text NOT NULL,
	-- Alerta que originó el bloqueo: misma esquema, misma transacción.
	alert_id text NOT NULL,
	started_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	ended_at timestamptz,
	end_cause text,
	CONSTRAINT ip_blocks_block_id_unique UNIQUE (block_id),
	CONSTRAINT ip_blocks_block_id_format CHECK (
		block_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT ip_blocks_alert_fk FOREIGN KEY (alert_id) REFERENCES alerts (alert_id),
	CONSTRAINT ip_blocks_expiry_after_start CHECK (expires_at > started_at),
	-- Fin y causa van juntos; la expiración se fecha en la expiración
	-- prevista y el desbloqueo no precede al inicio.
	CONSTRAINT ip_blocks_end_shape CHECK (
		(ended_at IS NULL AND end_cause IS NULL)
		OR (
			ended_at IS NOT NULL AND end_cause IS NOT NULL
			AND end_cause IN ('expired', 'unblocked')
			AND ended_at >= started_at
			AND (end_cause <> 'expired' OR ended_at = expires_at)
		)
	)
);

-- FR-082: un solo tramo abierto por IP; el segundo `INSERT` concurrente falla.
CREATE UNIQUE INDEX ip_blocks_one_open_per_ip ON ip_blocks (ip) WHERE ended_at IS NULL;
-- Listado: del más reciente al más antiguo por inicio (FR-026).
CREATE INDEX ip_blocks_started_at_idx ON ip_blocks (started_at DESC, id DESC);
CREATE INDEX ip_blocks_ip_idx ON ip_blocks (ip, started_at DESC);

-- El historial no se borra y lo único que cambia es el reinicio de un tramo
-- abierto y su fin, una sola vez.
CREATE FUNCTION ip_blocks_guard_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	IF TG_OP <> 'UPDATE' THEN
		RAISE EXCEPTION 'ip_blocks conserva su historial: % rechazado', TG_OP
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	IF NEW.block_id <> OLD.block_id OR NEW.ip <> OLD.ip
		OR NEW.alert_id <> OLD.alert_id OR NEW.started_at <> OLD.started_at THEN
		RAISE EXCEPTION 'ip_blocks: la identidad de un bloqueo no cambia'
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	IF OLD.ended_at IS NOT NULL THEN
		RAISE EXCEPTION 'ip_blocks: un bloqueo terminado no se modifica'
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	RETURN NEW;
END;
$fn$;

CREATE TRIGGER ip_blocks_reject_update_after_end
	BEFORE UPDATE ON ip_blocks
	FOR EACH ROW EXECUTE FUNCTION ip_blocks_guard_change();
CREATE TRIGGER ip_blocks_reject_delete
	BEFORE DELETE ON ip_blocks
	FOR EACH ROW EXECUTE FUNCTION ip_blocks_guard_change();
CREATE TRIGGER ip_blocks_reject_truncate
	BEFORE TRUNCATE ON ip_blocks
	FOR EACH STATEMENT EXECUTE FUNCTION ip_blocks_guard_change();
"#;

const DOWN: &str = "DROP TABLE ip_blocks; DROP FUNCTION ip_blocks_guard_change();";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
