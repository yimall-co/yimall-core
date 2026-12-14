//! Segundos factores y códigos de respaldo (US-012: FR-040 a FR-044; BR-026,
//! BR-029, NFR-006).
//!
//! - `second_factors`: a lo sumo uno por (cuenta, tipo). El secreto TOTP se
//!   guarda **cifrado** (`bytea`: versión, nonce y texto cifrado con su
//!   etiqueta; nunca en claro). Un factor `totp` siempre lleva secreto; uno
//!   `email` nunca lleva secreto ni paso TOTP. Un factor pendiente no tiene
//!   `confirmed_at` ni paso aceptado; uno activo siempre tiene `confirmed_at`.
//!   `last_accepted_step` es el último paso TOTP aceptado (FR-089).
//! - `backup_codes`: una fila por código (10 por cuenta, posiciones 0 a 9);
//!   solo el hash Argon2id y la marca de uso. El «10 por cuenta» lo aplica el
//!   dominio.
//!
//! Las claves foráneas apuntan solo a `accounts`, del mismo esquema.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE second_factors (
	account_id text NOT NULL REFERENCES accounts (sub) ON DELETE CASCADE,
	kind text NOT NULL,
	status text NOT NULL,
	secret_encrypted bytea,
	last_accepted_step bigint,
	created_at timestamptz NOT NULL,
	confirmed_at timestamptz,
	PRIMARY KEY (account_id, kind),
	CONSTRAINT second_factors_kind_valid CHECK (kind IN ('totp', 'email')),
	CONSTRAINT second_factors_status_valid CHECK (status IN ('pending', 'active')),
	-- Versión (1 byte) + nonce (12) + etiqueta GCM (16) + secreto (>= 16).
	CONSTRAINT second_factors_secret_shape CHECK (
		(kind = 'totp' AND secret_encrypted IS NOT NULL AND octet_length(secret_encrypted) >= 45)
		OR (kind = 'email' AND secret_encrypted IS NULL AND last_accepted_step IS NULL)
	),
	CONSTRAINT second_factors_status_matches_confirmation CHECK (
		(status = 'pending' AND confirmed_at IS NULL AND last_accepted_step IS NULL)
		OR (status = 'active' AND confirmed_at IS NOT NULL)
	),
	CONSTRAINT second_factors_step_non_negative CHECK (
		last_accepted_step IS NULL OR last_accepted_step >= 0
	),
	CONSTRAINT second_factors_confirmed_after_created CHECK (
		confirmed_at IS NULL OR confirmed_at >= created_at
	)
);

CREATE TABLE backup_codes (
	account_id text NOT NULL REFERENCES accounts (sub) ON DELETE CASCADE,
	slot smallint NOT NULL,
	code_hash text NOT NULL,
	issued_at timestamptz NOT NULL,
	used_at timestamptz,
	PRIMARY KEY (account_id, slot),
	CONSTRAINT backup_codes_slot_range CHECK (slot BETWEEN 0 AND 9),
	CONSTRAINT backup_codes_hash_argon2id CHECK (code_hash LIKE '$argon2id$%'),
	CONSTRAINT backup_codes_used_after_issue CHECK (used_at IS NULL OR used_at >= issued_at)
);
"#;

const DOWN: &str = "DROP TABLE backup_codes; DROP TABLE second_factors;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
