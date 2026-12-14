//! Cuentas y verificaciones del correo del autorregistro (US-001 a US-003).
//!
//! - `accounts`: el correo se guarda normalizado (minúsculas) y es único; el
//!   alias es único por su clave en minúsculas entre las cuentas que no están
//!   `borrada` (BR-003: la pendiente también lo ocupa; una cuenta borrada ya
//!   no tiene perfil, FR-034). Todas las columnas del alta son obligatorias:
//!   el administrador podrá crear cuentas sin perfil en un corte posterior,
//!   que relajará lo necesario (US-015).
//! - `registration_verifications`: a lo sumo una por cuenta (la nueva
//!   sustituye a la anterior); el código se guarda solo como hash y el token
//!   del navegador solo como hash (único). Clave foránea solo hacia una tabla
//!   del mismo esquema.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE accounts (
	sub text PRIMARY KEY,
	state text NOT NULL,
	origin text NOT NULL,
	email text NOT NULL,
	email_verified boolean NOT NULL,
	given_name text NOT NULL,
	family_name text NOT NULL,
	birth_date date NOT NULL,
	alias text,
	-- Alias en minúsculas: clave de unicidad (FR-016).
	alias_key text,
	phone text,
	password_hash text NOT NULL,
	terms_version text NOT NULL,
	terms_accepted_at timestamptz NOT NULL,
	created_at timestamptz NOT NULL,
	updated_at timestamptz NOT NULL,
	CONSTRAINT accounts_sub_format CHECK (
		sub ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
	),
	CONSTRAINT accounts_state_valid CHECK (
		state IN ('pending', 'active', 'deactivated', 'pending_deletion', 'deleted')
	),
	CONSTRAINT accounts_origin_valid CHECK (
		origin IN ('self_registration', 'admin_created', 'invitation')
	),
	CONSTRAINT accounts_email_normalized CHECK (
		email = lower(email) AND length(email) BETWEEN 3 AND 254
	),
	-- BR-003: sin verificar el correo la cuenta sigue pendiente, y una activa
	-- siempre lo verificó.
	CONSTRAINT accounts_verified_matches_state CHECK (
		(state <> 'pending' OR NOT email_verified)
		AND (state <> 'active' OR email_verified)
	),
	CONSTRAINT accounts_alias_shape CHECK (
		(alias IS NULL AND alias_key IS NULL)
		OR (alias IS NOT NULL AND alias_key IS NOT NULL AND alias_key = lower(alias))
	),
	CONSTRAINT accounts_password_hash_argon2id CHECK (password_hash LIKE '$argon2id$%'),
	CONSTRAINT accounts_updated_not_before_created CHECK (updated_at >= created_at)
);

-- FR-009, FR-011: un solo correo, una sola cuenta.
CREATE UNIQUE INDEX accounts_email_key ON accounts (email);
-- FR-016, BR-003: el alias lo ocupa toda cuenta que no está borrada.
CREATE UNIQUE INDEX accounts_alias_key_occupied ON accounts (alias_key)
	WHERE alias_key IS NOT NULL AND state <> 'deleted';

CREATE TABLE registration_verifications (
	account_id text PRIMARY KEY REFERENCES accounts (sub) ON DELETE CASCADE,
	-- Correo de destino del código.
	email text NOT NULL,
	code_hash text NOT NULL,
	browser_token_hash text NOT NULL,
	issued_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	failed_attempts integer NOT NULL,
	consumed_at timestamptz,
	CONSTRAINT registration_verifications_email_normalized CHECK (email = lower(email)),
	CONSTRAINT registration_verifications_code_hash_argon2id CHECK (code_hash LIKE '$argon2id$%'),
	CONSTRAINT registration_verifications_token_hash_format CHECK (
		browser_token_hash ~ '^[0-9a-f]{64}$'
	),
	CONSTRAINT registration_verifications_expiry_after_issue CHECK (expires_at > issued_at),
	CONSTRAINT registration_verifications_attempts_non_negative CHECK (failed_attempts >= 0),
	CONSTRAINT registration_verifications_consumed_after_issue CHECK (
		consumed_at IS NULL OR consumed_at >= issued_at
	)
);

-- FR-005: el token del navegador identifica una sola verificación.
CREATE UNIQUE INDEX registration_verifications_token_key
	ON registration_verifications (browser_token_hash);
"#;

const DOWN: &str = "DROP TABLE registration_verifications; DROP TABLE accounts;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
