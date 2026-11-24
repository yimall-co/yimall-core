-- Clientes registrados y initial access tokens (SPEC, sección 12).
--
-- Los secretos nunca se guardan en claro (NFR-002, NFR-009): del
-- `client_secret`, del registration access token y del initial access token
-- solo existe su hash (columnas `*_hash`).

CREATE TABLE clients (
	client_id text PRIMARY KEY,
	status text NOT NULL,
	trust_level text NOT NULL,
	registration_origin text NOT NULL,
	issued_at timestamptz NOT NULL,
	-- Hash del client_secret: solo existe si el método de autenticación usa
	-- secreto (FR-003, FR-004).
	secret_hash bytea,
	-- Hash del registration access token vigente; NULL cuando el cliente
	-- está revocado (BR-008).
	registration_token_hash bytea,
	-- Metadatos del cliente (RFC 7591) como objeto JSON; la forma la decide
	-- el adaptador de almacenamiento.
	metadata jsonb NOT NULL,
	-- NFR-007: alfanumérico de 30 a 36 caracteres.
	CONSTRAINT clients_client_id_format
		CHECK (char_length(client_id) BETWEEN 30 AND 36 AND client_id ~ '^[A-Za-z0-9]+$'),
	CONSTRAINT clients_status_valid
		CHECK (status IN ('active', 'suspended', 'revoked')),
	CONSTRAINT clients_trust_level_valid
		CHECK (trust_level IN ('first_party', 'third_party')),
	CONSTRAINT clients_registration_origin_valid
		CHECK (registration_origin IN ('open', 'token')),
	CONSTRAINT clients_secret_hash_not_empty
		CHECK (secret_hash IS NULL OR octet_length(secret_hash) > 0),
	CONSTRAINT clients_registration_token_hash_not_empty
		CHECK (registration_token_hash IS NULL OR octet_length(registration_token_hash) > 0),
	CONSTRAINT clients_metadata_is_object
		CHECK (jsonb_typeof(metadata) = 'object')
);

CREATE INDEX clients_issued_at_idx ON clients (issued_at);

CREATE TABLE initial_access_tokens (
	id text PRIMARY KEY,
	-- D-33: el hash es único, igual que el id.
	token_hash bytea NOT NULL UNIQUE,
	issued_at timestamptz NOT NULL,
	expires_at timestamptz NOT NULL,
	-- Instante de uso / de revocación; NULL si no ocurrió (FR-009, FR-090).
	used_at timestamptz,
	revoked_at timestamptz,
	CONSTRAINT initial_access_tokens_id_format
		CHECK (char_length(id) BETWEEN 1 AND 64 AND id ~ '^[A-Za-z0-9_-]+$'),
	CONSTRAINT initial_access_tokens_hash_not_empty
		CHECK (octet_length(token_hash) > 0),
	CONSTRAINT initial_access_tokens_expires_after_issued
		CHECK (expires_at > issued_at),
	-- D-14: un token usado no se revoca y uno revocado no se usa.
	CONSTRAINT initial_access_tokens_not_used_and_revoked
		CHECK (used_at IS NULL OR revoked_at IS NULL)
);
