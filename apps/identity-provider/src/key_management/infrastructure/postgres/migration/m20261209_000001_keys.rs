//! Claves (SPEC, sección 12): parte pública, estado, fechas y material
//! privado **cifrado**.
//!
//! El material privado nunca se guarda en claro (FR-031, NFR-001): solo las
//! columnas `private_*` con el nonce y el texto cifrado con su etiqueta, y
//! solo mientras la clave es siguiente, activa o retirada (BR-010).
//! NFR-007: los índices únicos parciales garantizan, con varias instancias,
//! una clave activa y a lo sumo una siguiente por algoritmo.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Crea el esquema del `search_path` si no existe (idempotente) y se niega a
/// continuar si las tablas fueran a caer en `public` (ADR-002). El rol SQL y
/// sus privilegios **no** se crean aquí: son de operación.
const ENSURE_SCHEMA: &str = r#"
DO $$
DECLARE
	target text := btrim(split_part(current_setting('search_path'), ',', 1), '" ');
BEGIN
	IF target = '' OR target = 'public' OR target LIKE '$%' THEN
		RAISE EXCEPTION 'el search_path debe apuntar al esquema del contexto, no a public'
			USING ERRCODE = 'invalid_schema_name';
	END IF;
	-- `CREATE SCHEMA` exige CREATE sobre la base incluso con IF NOT EXISTS y el
	-- esquema ya presente: solo se intenta si falta.
	IF NOT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = target) THEN
		EXECUTE format('CREATE SCHEMA IF NOT EXISTS %I', target);
	END IF;
END;
$$;
"#;

const UP: &str = r#"
CREATE TABLE keys (
	-- RFC 7638: SHA-256 del JWK público en base64url sin relleno (FR-005).
	kid text PRIMARY KEY,
	alg text NOT NULL,
	key_use text NOT NULL,
	kty text NOT NULL,
	crv text,
	-- Parte pública como JWK (RFC 7517); sin parámetros privados.
	public_jwk jsonb NOT NULL,
	status text NOT NULL,
	generated_at timestamptz NOT NULL,
	published_at timestamptz,
	activated_at timestamptz,
	retired_at timestamptz,
	expired_at timestamptz,
	revoked_at timestamptz,
	discarded_at timestamptz,
	-- Material privado PKCS#8 cifrado con AES-256-GCM (versión de formato,
	-- nonce de 96 bits y texto cifrado con su etiqueta). NULL al destruirse.
	private_format_version smallint,
	private_nonce bytea,
	private_ciphertext bytea,
	CONSTRAINT keys_kid_format CHECK (kid ~ '^[A-Za-z0-9_-]{43}$'),
	CONSTRAINT keys_alg_valid
		CHECK (alg IN ('RS256', 'ES256', 'EdDSA', 'RSA-OAEP', 'RSA-OAEP-256')),
	CONSTRAINT keys_use_matches_alg CHECK (
		(alg IN ('RS256', 'ES256', 'EdDSA') AND key_use = 'sig')
		OR (alg IN ('RSA-OAEP', 'RSA-OAEP-256') AND key_use = 'enc')
	),
	-- BR-003 / FR-004: RSA, EC con P-256 u OKP con Ed25519.
	CONSTRAINT keys_type_matches_alg CHECK (
		(alg IN ('RS256', 'RSA-OAEP', 'RSA-OAEP-256') AND kty = 'RSA' AND crv IS NULL)
		OR (alg = 'ES256' AND kty = 'EC' AND crv = 'P-256')
		OR (alg = 'EdDSA' AND kty = 'OKP' AND crv = 'Ed25519')
	),
	CONSTRAINT keys_status_valid
		CHECK (status IN ('next', 'active', 'retired', 'expired', 'revoked', 'discarded')),
	CONSTRAINT keys_public_jwk_is_public CHECK (
		jsonb_typeof(public_jwk) = 'object'
		AND NOT (public_jwk ?| ARRAY['d', 'p', 'q', 'dp', 'dq', 'qi', 'oth', 'k'])
	),
	-- BR-010: el material existe si y solo si la clave es siguiente, activa o
	-- retirada; los tres campos van juntos.
	CONSTRAINT keys_private_material_matches_status CHECK (
		(status IN ('next', 'active', 'retired')) = (private_ciphertext IS NOT NULL)
	),
	CONSTRAINT keys_private_material_complete CHECK (
		(private_ciphertext IS NULL AND private_nonce IS NULL AND private_format_version IS NULL)
		OR (
			private_ciphertext IS NOT NULL
			AND octet_length(private_nonce) = 12
			AND private_format_version > 0
			AND octet_length(private_ciphertext) > 16
		)
	),
	-- Cada estado exige su fecha (SPEC, sección 12).
	CONSTRAINT keys_status_dates CHECK (
		(status <> 'next' OR published_at IS NOT NULL)
		AND (status <> 'active' OR activated_at IS NOT NULL)
		AND (status <> 'retired' OR (retired_at IS NOT NULL AND activated_at IS NOT NULL))
		AND (status <> 'expired' OR (expired_at IS NOT NULL AND activated_at IS NOT NULL))
		AND (status <> 'revoked' OR revoked_at IS NOT NULL)
		AND (status <> 'discarded' OR discarded_at IS NOT NULL)
	)
);

-- NFR-007: exactamente una activa y a lo sumo una siguiente por algoritmo,
-- también con varias instancias escribiendo a la vez.
CREATE UNIQUE INDEX keys_one_active_per_alg ON keys (alg) WHERE status = 'active';
CREATE UNIQUE INDEX keys_one_next_per_alg ON keys (alg) WHERE status = 'next';

CREATE INDEX keys_generated_at_idx ON keys (generated_at, kid);
"#;

const DOWN: &str = "DROP TABLE keys;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, ENSURE_SCHEMA).await?;
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
