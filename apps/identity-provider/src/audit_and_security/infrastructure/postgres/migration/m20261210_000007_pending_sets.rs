//! SETs pendientes de un stream (FR-049, FR-058, FR-061, FR-068, BR-025).
//!
//! Guarda lo que la emisión (T-05) y la entrega (T-06) necesitan: los claims
//! exactos que se firman, el JWS cuando ya se firmó, el estado de entrega y
//! la política de reintentos de firma. Un SET sin `jws` está pendiente de
//! firma. No hay clave foránea a `streams` (se borran juntos en la
//! transacción que elimina el stream, FR-042). En los `CHECK` sobre columnas
//! que admiten `NULL` se compara con `IS NOT NULL` para que un `NULL` no
//! pase.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE pending_sets (
	id bigserial PRIMARY KEY,
	jti text NOT NULL,
	client_id text NOT NULL,
	-- URI del evento del SET (BR-016 o verificación de SSF).
	event_uri text NOT NULL,
	-- Claims exactos que se firman (JSON); llevan el `sub`.
	claims text NOT NULL,
	-- JWS compacto firmado; nulo mientras el SET está pendiente de firma.
	jws text,
	generated_at timestamptz NOT NULL,
	state text NOT NULL,
	sign_attempts integer NOT NULL DEFAULT 0,
	next_sign_attempt_at timestamptz NOT NULL,
	resolved_at timestamptz,
	discard_reason text,
	CONSTRAINT pending_sets_jti_unique UNIQUE (jti),
	CONSTRAINT pending_sets_jti_shape CHECK (
		char_length(jti) BETWEEN 1 AND 128 AND jti !~ '[[:space:][:cntrl:]]'
	),
	CONSTRAINT pending_sets_client_id_shape CHECK (
		char_length(client_id) BETWEEN 1 AND 128 AND client_id !~ '[[:space:][:cntrl:]]'
	),
	CONSTRAINT pending_sets_event_uri_nonempty CHECK (char_length(event_uri) > 0),
	CONSTRAINT pending_sets_claims_nonempty CHECK (char_length(claims) > 0),
	CONSTRAINT pending_sets_jws_nonempty CHECK (jws IS NULL OR char_length(jws) > 0),
	CONSTRAINT pending_sets_state_values CHECK (state IN ('pending', 'delivered', 'discarded')),
	CONSTRAINT pending_sets_attempts_nonnegative CHECK (sign_attempts >= 0),
	CONSTRAINT pending_sets_reason_values CHECK (
		discard_reason IS NULL
		OR discard_reason IN ('emission_exhausted', 'push_window_elapsed', 'poll_window_elapsed')
	),
	-- Coherencia estado / resolución / motivo / firma.
	CONSTRAINT pending_sets_state_shape CHECK (
		(state = 'pending' AND resolved_at IS NULL AND discard_reason IS NULL)
		OR (state = 'delivered' AND jws IS NOT NULL AND resolved_at IS NOT NULL
			AND discard_reason IS NULL)
		OR (state = 'discarded' AND resolved_at IS NOT NULL AND discard_reason IS NOT NULL)
	)
);
-- Entrega (T-06): SETs firmados y pendientes de un cliente, del más antiguo.
CREATE INDEX pending_sets_deliverable_idx
	ON pending_sets (client_id, generated_at, id)
	WHERE state = 'pending' AND jws IS NOT NULL;
-- Firma con reintentos: SETs pendientes sin firmar y su siguiente intento.
CREATE INDEX pending_sets_unsigned_idx
	ON pending_sets (next_sign_attempt_at, id)
	WHERE state = 'pending' AND jws IS NULL;
-- Eliminar el stream de un cliente borra todos sus SETs (FR-042).
CREATE INDEX pending_sets_client_idx ON pending_sets (client_id);
"#;

const DOWN: &str = "DROP TABLE pending_sets;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
