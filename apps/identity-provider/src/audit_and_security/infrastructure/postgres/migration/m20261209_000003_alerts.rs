//! Alertas de detección (FR-009 a FR-017, BR-004 a BR-006).
//!
//! Sin clave foránea hacia otras tablas ni hacia otros esquemas: la alerta es
//! un *snapshot* mínimo (tipo, sujeto, ventana, umbral, conteos observados e
//! instante), no referencia el evento de origen porque la copia central se
//! purga a los 90 días. Las alertas son inmutables y permanentes (FR-016):
//! un trigger rechaza `UPDATE`, `DELETE` y `TRUNCATE`.
//!
//! La deduplicación fija (FR-014) lee la última alerta del tipo y sujeto
//! (índice `alerts_dedup_idx`) bajo un candado consultivo por transacción que
//! toma el repositorio; no necesita tabla propia.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE alerts (
	id bigserial PRIMARY KEY,
	-- Id opaco de la alerta (UUID en minúsculas).
	alert_id text NOT NULL,
	detection_type text NOT NULL,
	-- Sujeto: clave (`ip`, `sub`, `client_id`, `kid`) y valor.
	subject_kind text NOT NULL,
	subject_value text NOT NULL,
	-- Solo en las detecciones de umbral.
	window_start timestamptz,
	window_end timestamptz,
	threshold_failures integer,
	threshold_distinct integer,
	observed_failures bigint,
	observed_distinct bigint,
	-- Solo en «fallos operativos»: distingue los dos `type` del webhook.
	operational_kind text,
	raised_at timestamptz NOT NULL,
	CONSTRAINT alerts_alert_id_unique UNIQUE (alert_id),
	CONSTRAINT alerts_alert_id_format CHECK (
		alert_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT alerts_detection_type_valid CHECK (detection_type IN (
		'ip_many_accounts', 'account_many_ips', 'credential_reuse', 'operational_failure'
	)),
	-- El tipo fija la clase de sujeto.
	CONSTRAINT alerts_subject_matches_type CHECK (
		(detection_type = 'ip_many_accounts' AND subject_kind = 'ip')
		OR (detection_type = 'account_many_ips' AND subject_kind = 'sub')
		OR (detection_type = 'credential_reuse' AND subject_kind = 'client_id')
		OR (detection_type = 'operational_failure' AND subject_kind = 'kid')
	),
	CONSTRAINT alerts_sub_format CHECK (
		subject_kind <> 'sub'
		OR subject_value ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
	),
	CONSTRAINT alerts_text_subject_format CHECK (
		subject_kind NOT IN ('client_id', 'kid')
		OR (length(subject_value) BETWEEN 1 AND 128 AND subject_value !~ '\s')
	),
	-- Detecciones de umbral: ventana y conteos completos y coherentes;
	-- detecciones por hecho: ninguno de ellos.
	CONSTRAINT alerts_threshold_shape CHECK (
		(
			detection_type IN ('ip_many_accounts', 'account_many_ips')
			AND window_start IS NOT NULL AND window_end IS NOT NULL
			AND window_end > window_start
			AND threshold_failures IS NOT NULL AND threshold_distinct IS NOT NULL
			AND observed_failures IS NOT NULL AND observed_distinct IS NOT NULL
			AND threshold_failures >= 1 AND threshold_distinct >= 1
			AND observed_failures >= threshold_failures
			AND observed_distinct >= threshold_distinct
		) OR (
			detection_type IN ('credential_reuse', 'operational_failure')
			AND window_start IS NULL AND window_end IS NULL
			AND threshold_failures IS NULL AND threshold_distinct IS NULL
			AND observed_failures IS NULL AND observed_distinct IS NULL
		)
	),
	CONSTRAINT alerts_operational_kind_shape CHECK (
		(detection_type = 'operational_failure'
			AND operational_kind IS NOT NULL
			AND operational_kind IN ('rotation_failure', 'limit_disable'))
		OR (detection_type <> 'operational_failure' AND operational_kind IS NULL)
	)
);

-- Deduplicación (FR-014): última alerta por tipo y sujeto.
CREATE INDEX alerts_dedup_idx ON alerts (detection_type, subject_kind, subject_value, raised_at DESC);
-- La consulta ordena por instante y, a igual instante, por creación, de más
-- reciente a más antigua (FR-017); y filtra por sujeto.
CREATE INDEX alerts_raised_at_idx ON alerts (raised_at DESC, id DESC);
CREATE INDEX alerts_subject_idx ON alerts (subject_kind, subject_value, raised_at DESC);

-- FR-016: las alertas son inmutables y permanentes. Además de que el puerto
-- solo inserta, la base rechaza UPDATE, DELETE y TRUNCATE.
CREATE FUNCTION alerts_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'alerts es inmutable y permanente (FR-016): % rechazado', TG_OP
		USING ERRCODE = 'integrity_constraint_violation';
END;
$fn$;

CREATE TRIGGER alerts_reject_update
	BEFORE UPDATE ON alerts
	FOR EACH ROW EXECUTE FUNCTION alerts_reject_change();
CREATE TRIGGER alerts_reject_delete
	BEFORE DELETE ON alerts
	FOR EACH ROW EXECUTE FUNCTION alerts_reject_change();
CREATE TRIGGER alerts_reject_truncate
	BEFORE TRUNCATE ON alerts
	FOR EACH STATEMENT EXECUTE FUNCTION alerts_reject_change();
"#;

const DOWN: &str = "DROP TABLE alerts; DROP FUNCTION alerts_reject_change();";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
