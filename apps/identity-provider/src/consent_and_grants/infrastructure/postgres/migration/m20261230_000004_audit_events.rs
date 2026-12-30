//! Local audit trail (FR-048, FR-049): immutable and permanent (NFR-009).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	occurred_at timestamptz NOT NULL,
	sub text,
	client_id text,
	scopes jsonb NOT NULL,
	claims jsonb NOT NULL,
	cause text,
	actor_type text NOT NULL,
	-- The account of a user or an administrator.
	actor_id text,
	ip text,
	user_agent text
);
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at DESC, id DESC);
CREATE INDEX audit_events_sub_idx ON audit_events (sub, occurred_at DESC, id DESC)
	WHERE sub IS NOT NULL;
CREATE INDEX audit_events_type_idx ON audit_events (event_type, occurred_at DESC, id DESC);

CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events is immutable and permanent (NFR-009): % rejected', TG_OP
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
