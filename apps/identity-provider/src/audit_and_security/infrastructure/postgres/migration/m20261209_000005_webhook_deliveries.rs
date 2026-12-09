//! Entregas de alertas al webhook del operador (FR-018 a FR-022, FR-076).
//!
//! Una fila por alerta, creada en la **misma transacción** que la alerta
//! (entrega fiable) y solo si el webhook estaba configurado. El cuerpo JSON
//! se guarda tal cual se firma y se reenvía. No guarda la URL ni el secreto
//! (NFR-005). `next_attempt_at` hace de cola: un ejecutor toma las debidas
//! con `FOR UPDATE SKIP LOCKED` y las arrienda empujando ese instante.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE webhook_deliveries (
	id bigserial PRIMARY KEY,
	alert_id text NOT NULL,
	body text NOT NULL,
	created_at timestamptz NOT NULL,
	failed_attempts integer NOT NULL DEFAULT 0,
	next_attempt_at timestamptz NOT NULL,
	delivered_at timestamptz,
	CONSTRAINT webhook_deliveries_alert_unique UNIQUE (alert_id),
	CONSTRAINT webhook_deliveries_alert_fk FOREIGN KEY (alert_id) REFERENCES alerts (alert_id),
	CONSTRAINT webhook_deliveries_body_not_empty CHECK (length(body) > 0),
	CONSTRAINT webhook_deliveries_attempts_non_negative CHECK (failed_attempts >= 0)
);

-- Cola de pendientes: solo lo no confirmado, por instante del siguiente intento.
CREATE INDEX webhook_deliveries_due_idx
	ON webhook_deliveries (next_attempt_at, id) WHERE delivered_at IS NULL;

-- Las entregas no se borran ni cambian de alerta ni de cuerpo, y una
-- confirmada no vuelve a cambiar.
CREATE FUNCTION webhook_deliveries_guard_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	IF TG_OP <> 'UPDATE' THEN
		RAISE EXCEPTION 'webhook_deliveries no se borra: % rechazado', TG_OP
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	IF NEW.alert_id <> OLD.alert_id OR NEW.body <> OLD.body
		OR NEW.created_at <> OLD.created_at THEN
		RAISE EXCEPTION 'webhook_deliveries: alerta, cuerpo y creación no cambian'
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	IF OLD.delivered_at IS NOT NULL THEN
		RAISE EXCEPTION 'webhook_deliveries: una entrega confirmada no se modifica'
			USING ERRCODE = 'integrity_constraint_violation';
	END IF;
	RETURN NEW;
END;
$fn$;

CREATE TRIGGER webhook_deliveries_guard_update
	BEFORE UPDATE ON webhook_deliveries
	FOR EACH ROW EXECUTE FUNCTION webhook_deliveries_guard_change();
CREATE TRIGGER webhook_deliveries_reject_delete
	BEFORE DELETE ON webhook_deliveries
	FOR EACH ROW EXECUTE FUNCTION webhook_deliveries_guard_change();
CREATE TRIGGER webhook_deliveries_reject_truncate
	BEFORE TRUNCATE ON webhook_deliveries
	FOR EACH STATEMENT EXECUTE FUNCTION webhook_deliveries_guard_change();
"#;

const DOWN: &str =
	"DROP TABLE webhook_deliveries; DROP FUNCTION webhook_deliveries_guard_change();";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
