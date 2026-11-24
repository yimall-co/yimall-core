//! Conversión entre el dominio y las filas SQL.
//!
//! El esquema de persistencia vive solo aquí y en `migrations/` (la
//! infraestructura): el dominio entrega y recibe primitivas
//! (`ClientMetadataPrimitives`, `ClientSnapshot`, `InitialAccessTokenSnapshot`).
//! Los instantes se guardan como `timestamptz` y se leen como segundos
//! desde la época; nunca se interpolan valores en el SQL.

use postgres::Row;
use serde_json::{Map, Value, json};

use super::error::corrupt_data;
use crate::client_registry::domain::{
	Client, ClientId, ClientMetadata, ClientMetadataPrimitives, ClientSecretHash, ClientSnapshot,
	ClientStatus, EncryptionPrimitives, InitialAccessToken, InitialAccessTokenId,
	InitialAccessTokenSnapshot, RegistrationOrigin, TokenHash, TrustLevel,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Clave del nombre del cliente dentro de `metadata`; la usa el listado para
/// no rehidratar todo el agregado.
pub(super) const CLIENT_NAME_KEY: &str = "client_name";

/// Columnas de `clients` en el orden que espera [`client_from_row`].
pub(super) const CLIENT_COLUMNS: &str = "client_id, status, trust_level, registration_origin, \
	EXTRACT(EPOCH FROM issued_at)::bigint AS issued_at, secret_hash, registration_token_hash, \
	metadata";

/// Columnas de `initial_access_tokens` en el orden que espera
/// [`token_from_row`].
pub(super) const TOKEN_COLUMNS: &str = "id, token_hash, \
	EXTRACT(EPOCH FROM issued_at)::bigint AS issued_at, \
	EXTRACT(EPOCH FROM expires_at)::bigint AS expires_at, \
	EXTRACT(EPOCH FROM used_at)::bigint AS used_at, \
	EXTRACT(EPOCH FROM revoked_at)::bigint AS revoked_at";

// ---- Metadatos <-> JSON ---------------------------------------------------

fn encryption_to_json(pair: Option<&EncryptionPrimitives>) -> Value {
	pair.map_or(
		Value::Null,
		|pair| json!({"alg": pair.alg, "enc": pair.enc}),
	)
}

/// Metadatos -> objeto JSON (`clients.metadata`).
pub(super) fn metadata_to_json(primitives: &ClientMetadataPrimitives) -> Value {
	json!({
		"redirect_uris": primitives.redirect_uris,
		"grant_types": primitives.grant_types,
		"response_types": primitives.response_types,
		"token_endpoint_auth_method": primitives.token_endpoint_auth_method,
		"token_endpoint_auth_signing_alg": primitives.token_endpoint_auth_signing_alg,
		"scope": primitives.scope,
		"application_type": primitives.application_type,
		CLIENT_NAME_KEY: primitives.client_name,
		"contacts": primitives.contacts,
		"software_id": primitives.software_id,
		"software_version": primitives.software_version,
		"logo_uri": primitives.logo_uri,
		"client_uri": primitives.client_uri,
		"policy_uri": primitives.policy_uri,
		"tos_uri": primitives.tos_uri,
		"jwks": primitives.jwks,
		"jwks_uri": primitives.jwks_uri,
		"id_token_signed_response_alg": primitives.id_token_signed_response_alg,
		"subject_type": primitives.subject_type,
		"sector_identifier_uri": primitives.sector_identifier_uri,
		"id_token_encryption": encryption_to_json(primitives.id_token_encryption.as_ref()),
		"userinfo_signed_response_alg": primitives.userinfo_signed_response_alg,
		"userinfo_encryption": encryption_to_json(primitives.userinfo_encryption.as_ref()),
		"request_object_signing_alg": primitives.request_object_signing_alg,
		"request_object_encryption":
			encryption_to_json(primitives.request_object_encryption.as_ref()),
		"request_uris": primitives.request_uris,
		"post_logout_redirect_uris": primitives.post_logout_redirect_uris,
	})
}

/// Lector de un objeto JSON con errores uniformes (`corrupt_data`).
struct Fields<'a>(&'a Map<String, Value>);

impl Fields<'_> {
	fn required_string(&self, key: &str) -> Result<String, DomainError> {
		self.0
			.get(key)
			.and_then(Value::as_str)
			.map(str::to_owned)
			.ok_or_else(corrupt_data)
	}

	fn optional_string(&self, key: &str) -> Result<Option<String>, DomainError> {
		match self.0.get(key) {
			None | Some(Value::Null) => Ok(None),
			Some(Value::String(text)) => Ok(Some(text.clone())),
			Some(_) => Err(corrupt_data()),
		}
	}

	fn strings(&self, key: &str) -> Result<Vec<String>, DomainError> {
		match self.0.get(key) {
			None | Some(Value::Null) => Ok(Vec::new()),
			Some(Value::Array(items)) => items
				.iter()
				.map(|item| item.as_str().map(str::to_owned).ok_or_else(corrupt_data))
				.collect(),
			Some(_) => Err(corrupt_data()),
		}
	}

	fn encryption(&self, key: &str) -> Result<Option<EncryptionPrimitives>, DomainError> {
		match self.0.get(key) {
			None | Some(Value::Null) => Ok(None),
			Some(Value::Object(pair)) => {
				let pair = Fields(pair);
				Ok(Some(EncryptionPrimitives {
					alg: pair.required_string("alg")?,
					enc: pair.required_string("enc")?,
				}))
			}
			Some(_) => Err(corrupt_data()),
		}
	}

	fn json(&self, key: &str) -> Option<Value> {
		self.0.get(key).filter(|value| !value.is_null()).cloned()
	}
}

/// Objeto JSON (`clients.metadata`) -> metadatos primitivos.
pub(super) fn metadata_from_json(value: &Value) -> Result<ClientMetadataPrimitives, DomainError> {
	let fields = Fields(value.as_object().ok_or_else(corrupt_data)?);
	Ok(ClientMetadataPrimitives {
		redirect_uris: fields.strings("redirect_uris")?,
		grant_types: fields.strings("grant_types")?,
		response_types: fields.strings("response_types")?,
		token_endpoint_auth_method: fields.required_string("token_endpoint_auth_method")?,
		token_endpoint_auth_signing_alg: fields
			.optional_string("token_endpoint_auth_signing_alg")?,
		scope: fields.strings("scope")?,
		application_type: fields.required_string("application_type")?,
		client_name: fields.optional_string(CLIENT_NAME_KEY)?,
		contacts: fields.strings("contacts")?,
		software_id: fields.optional_string("software_id")?,
		software_version: fields.optional_string("software_version")?,
		logo_uri: fields.optional_string("logo_uri")?,
		client_uri: fields.optional_string("client_uri")?,
		policy_uri: fields.optional_string("policy_uri")?,
		tos_uri: fields.optional_string("tos_uri")?,
		jwks: fields.json("jwks"),
		jwks_uri: fields.optional_string("jwks_uri")?,
		id_token_signed_response_alg: fields.required_string("id_token_signed_response_alg")?,
		subject_type: fields.required_string("subject_type")?,
		sector_identifier_uri: fields.optional_string("sector_identifier_uri")?,
		id_token_encryption: fields.encryption("id_token_encryption")?,
		userinfo_signed_response_alg: fields.optional_string("userinfo_signed_response_alg")?,
		userinfo_encryption: fields.encryption("userinfo_encryption")?,
		request_object_signing_alg: fields.optional_string("request_object_signing_alg")?,
		request_object_encryption: fields.encryption("request_object_encryption")?,
		request_uris: fields.strings("request_uris")?,
		post_logout_redirect_uris: fields.strings("post_logout_redirect_uris")?,
	})
}

// ---- Cliente --------------------------------------------------------------

/// Valores de una fila de `clients`, listos para enlazar como parámetros.
pub(super) struct ClientRow {
	pub(super) client_id: String,
	pub(super) status: &'static str,
	pub(super) trust_level: &'static str,
	pub(super) origin: &'static str,
	pub(super) issued_at: i64,
	pub(super) secret_hash: Option<Vec<u8>>,
	pub(super) registration_token_hash: Option<Vec<u8>>,
	pub(super) metadata: Value,
}

impl ClientRow {
	pub(super) fn from_client(client: &Client) -> Self {
		let snapshot = client.snapshot();
		Self {
			client_id: snapshot.id.as_str().to_owned(),
			status: snapshot.status.as_str(),
			trust_level: snapshot.trust_level.as_str(),
			origin: snapshot.origin.as_str(),
			issued_at: snapshot.issued_at.epoch_secs(),
			secret_hash: snapshot
				.secret_hash
				.as_ref()
				.map(|hash| hash.as_bytes().to_vec()),
			registration_token_hash: snapshot
				.registration_token_hash
				.as_ref()
				.map(|hash| hash.as_bytes().to_vec()),
			metadata: metadata_to_json(&snapshot.metadata.to_primitives()),
		}
	}
}

/// Fila de `clients` (con [`CLIENT_COLUMNS`]) -> agregado rehidratado.
pub(super) fn client_from_row(row: &Row) -> Result<Client, DomainError> {
	let read = |_| corrupt_data();
	let metadata_json: Value = row.try_get("metadata").map_err(read)?;
	let secret_hash: Option<Vec<u8>> = row.try_get("secret_hash").map_err(read)?;
	let registration_token_hash: Option<Vec<u8>> =
		row.try_get("registration_token_hash").map_err(read)?;
	let status: String = row.try_get("status").map_err(read)?;
	let trust_level: String = row.try_get("trust_level").map_err(read)?;
	let origin: String = row.try_get("registration_origin").map_err(read)?;
	let client_id: String = row.try_get("client_id").map_err(read)?;
	let issued_at: i64 = row.try_get("issued_at").map_err(read)?;
	let rehydrate = || -> Result<Client, DomainError> {
		Client::restore(ClientSnapshot {
			id: ClientId::parse(&client_id)?,
			metadata: ClientMetadata::from_primitives(metadata_from_json(&metadata_json)?)?,
			status: ClientStatus::parse(&status)?,
			trust_level: TrustLevel::parse(&trust_level)?,
			origin: RegistrationOrigin::parse(&origin)?,
			issued_at: Timestamp::from_epoch_secs(issued_at),
			secret_hash: secret_hash.map(ClientSecretHash::from_bytes).transpose()?,
			registration_token_hash: registration_token_hash
				.map(TokenHash::from_bytes)
				.transpose()?,
		})
	};
	rehydrate().map_err(|_| corrupt_data())
}

// ---- Initial access token -------------------------------------------------

/// Valores de una fila de `initial_access_tokens`.
pub(super) struct TokenRow {
	pub(super) id: String,
	pub(super) token_hash: Vec<u8>,
	pub(super) issued_at: i64,
	pub(super) expires_at: i64,
	pub(super) used_at: Option<i64>,
	pub(super) revoked_at: Option<i64>,
}

impl TokenRow {
	pub(super) fn from_token(token: &InitialAccessToken) -> Self {
		let snapshot = token.snapshot();
		Self {
			id: snapshot.id.as_str().to_owned(),
			token_hash: snapshot.token_hash.as_bytes().to_vec(),
			issued_at: snapshot.issued_at.epoch_secs(),
			expires_at: snapshot.expires_at.epoch_secs(),
			used_at: snapshot.used_at.map(|at| at.epoch_secs()),
			revoked_at: snapshot.revoked_at.map(|at| at.epoch_secs()),
		}
	}
}

/// Fila de `initial_access_tokens` (con [`TOKEN_COLUMNS`]) -> agregado.
pub(super) fn token_from_row(row: &Row) -> Result<InitialAccessToken, DomainError> {
	let read = |_| corrupt_data();
	let id: String = row.try_get("id").map_err(read)?;
	let token_hash: Vec<u8> = row.try_get("token_hash").map_err(read)?;
	let issued_at: i64 = row.try_get("issued_at").map_err(read)?;
	let expires_at: i64 = row.try_get("expires_at").map_err(read)?;
	let used_at: Option<i64> = row.try_get("used_at").map_err(read)?;
	let revoked_at: Option<i64> = row.try_get("revoked_at").map_err(read)?;
	let at = Timestamp::from_epoch_secs;
	InitialAccessToken::restore(InitialAccessTokenSnapshot {
		id: InitialAccessTokenId::parse(&id).map_err(|_| corrupt_data())?,
		token_hash: TokenHash::from_bytes(token_hash).map_err(|_| corrupt_data())?,
		issued_at: at(issued_at),
		expires_at: at(expires_at),
		used_at: used_at.map(at),
		revoked_at: revoked_at.map(at),
	})
	.map_err(|_| corrupt_data())
}
