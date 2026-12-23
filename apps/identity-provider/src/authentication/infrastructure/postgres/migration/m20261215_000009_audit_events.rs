//! Local audit trail of the context (US-013, FR-085, FR-086, BR-020,
//! NFR-010).
//!
//! It is kept **indefinitely**: no expiration column, no partial index by age
//! and no purge routine, and **no foreign key** towards other schemas (the
//! `sub` belongs to `identity-and-accounts`, the `sid` is a plain value: the
//! session row is deleted while the event stays). It is immutable: a trigger
//! rejects `UPDATE`, `DELETE` and `TRUNCATE`.
//!
//! It stores the type, the `sub`, the `client_id`, the `sid`, the cause, the
//! administrator (only for the query of the trail itself), the IP, the user
//! agent and the instant: no password, code, secret, hash, token or cookie
//! value. A `NULL` IP or user agent means «absent». The published events carry
//! the identifier of their outbox message (`source_event_id`); the local-only
//! ones never do (decision 3, FR-076).

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE audit_events (
	id bigserial PRIMARY KEY,
	event_type text NOT NULL,
	subject text,
	client_id text,
	sid text,
	cause text,
	-- Only the query of the trail itself has an administrator.
	administrator_id text,
	ip text,
	user_agent text,
	occurred_at timestamptz NOT NULL,
	-- Identifier of the event in the outbox (FR-106).
	source_event_id text,
	CONSTRAINT audit_events_source_event_id_unique UNIQUE (source_event_id),
	CONSTRAINT audit_events_type_valid CHECK (event_type IN (
		'login_succeeded', 'login_blocked', 'credentials_rejected', 'totp_rejected',
		'email_code_rejected', 'backup_code_rejected', 'factor_enrolled',
		'backup_codes_issued', 'password_changed', 'session_closed', 'notice_failed',
		'audit_queried'
	)),
	CONSTRAINT audit_events_subject_required CHECK (
		event_type NOT IN (
			'login_succeeded', 'totp_rejected', 'backup_code_rejected', 'factor_enrolled',
			'backup_codes_issued', 'password_changed', 'session_closed'
		)
		OR subject IS NOT NULL
	),
	CONSTRAINT audit_events_subject_format CHECK (
		subject IS NULL
		OR subject ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT audit_events_sid_required CHECK (
		event_type NOT IN ('login_succeeded', 'session_closed') OR sid IS NOT NULL
	),
	CONSTRAINT audit_events_sid_format CHECK (sid IS NULL OR sid ~ '^[A-Za-z0-9_-]{43}$'),
	CONSTRAINT audit_events_client_format CHECK (
		client_id IS NULL
		OR (char_length(client_id) BETWEEN 1 AND 128 AND client_id !~ '[[:cntrl:][:space:]]')
	),
	-- The cause is a short literal and only some kinds carry one.
	CONSTRAINT audit_events_cause_format CHECK (cause IS NULL OR cause ~ '^[a-z0-9_]{1,64}$'),
	CONSTRAINT audit_events_cause_shape CHECK (
		CASE event_type
			WHEN 'session_closed' THEN cause IS NOT NULL AND cause IN (
				'logout', 'account_removal', 'password_recovery', 'password_change', 'expiration'
			)
			WHEN 'notice_failed' THEN cause IS NOT NULL AND cause IN (
				'new_browser', 'lockout', 'password_changed', 'factor_enrolled'
			)
			WHEN 'factor_enrolled' THEN cause IS NOT NULL AND cause IN ('totp', 'email')
			WHEN 'email_code_rejected' THEN cause IS NOT NULL AND cause IN ('second_factor', 'enrollment', 'recovery')
			WHEN 'totp_rejected' THEN cause IS NOT NULL AND cause IN ('second_factor', 'enrollment', 'recovery')
			WHEN 'backup_code_rejected' THEN cause IS NOT NULL AND cause IN ('second_factor', 'recovery')
			ELSE cause IS NULL
		END
	),
	CONSTRAINT audit_events_administrator_shape CHECK (
		(event_type = 'audit_queried'
			AND administrator_id IS NOT NULL
			AND char_length(administrator_id) BETWEEN 1 AND 128
			AND administrator_id !~ '[[:cntrl:][:space:]]')
		OR (event_type <> 'audit_queried' AND administrator_id IS NULL)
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
	-- A published event is linked with its outbox message; a local-only one
	-- is not (decision 3: the failures identity publishes stay local).
	CONSTRAINT audit_events_published_shape CHECK (
		(event_type IN (
			'login_succeeded', 'login_blocked', 'email_code_rejected', 'backup_code_rejected',
			'factor_enrolled', 'backup_codes_issued', 'password_changed', 'session_closed'
		)) = (source_event_id IS NOT NULL)
	)
);

-- The query orders by instant and, at an equal instant, by recording, newest
-- first (FR-087); and filters by `sub` and type.
CREATE INDEX audit_events_occurred_at_idx ON audit_events (occurred_at DESC, id DESC);
CREATE INDEX audit_events_subject_idx ON audit_events (subject, occurred_at DESC, id DESC)
	WHERE subject IS NOT NULL;
CREATE INDEX audit_events_type_idx ON audit_events (event_type, occurred_at DESC, id DESC);

-- NFR-010: immutable and permanent. Besides the ports only inserting, the
-- database rejects UPDATE, DELETE and TRUNCATE.
CREATE FUNCTION audit_events_reject_change() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
	RAISE EXCEPTION 'audit_events is immutable and permanent (NFR-010): % rejected', TG_OP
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
