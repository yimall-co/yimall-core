//! Conversión entre el dominio y las entidades SeaORM.
//!
//! El esquema de persistencia vive solo aquí, en `entity/` y en
//! `migration/` (la infraestructura): el dominio entrega y recibe
//! primitivas (`ClientMetadataPrimitives`, `ClientSnapshot`,
//! `InitialAccessTokenSnapshot`). Los instantes se guardan como
//! `timestamptz` y se leen como segundos desde la época.

use sea_orm::ActiveValue::Set;
use sea_orm::prelude::DateTimeUtc;
use serde_json::{Map, Value, json};

use super::entity::{client, initial_access_token};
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

/// Segundos desde la época -> instante de la columna `timestamptz`.
pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instante fuera del rango del almacenamiento"))
}

/// Instante de la columna `timestamptz` -> [`Timestamp`].
pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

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

/// Agregado -> entidad lista para insertar (todos los campos definidos).
pub(super) fn client_to_active(client: &Client) -> Result<client::ActiveModel, DomainError> {
	let snapshot = client.snapshot();
	Ok(client::ActiveModel {
		client_id: Set(snapshot.id.as_str().to_owned()),
		status: Set(snapshot.status.as_str().to_owned()),
		trust_level: Set(snapshot.trust_level.as_str().to_owned()),
		registration_origin: Set(snapshot.origin.as_str().to_owned()),
		issued_at: Set(to_datetime(snapshot.issued_at)?),
		secret_hash: Set(snapshot
			.secret_hash
			.as_ref()
			.map(|hash| hash.as_bytes().to_vec())),
		registration_token_hash: Set(snapshot
			.registration_token_hash
			.as_ref()
			.map(|hash| hash.as_bytes().to_vec())),
		metadata: Set(metadata_to_json(&snapshot.metadata.to_primitives())),
		tokens_invalid_before: Set(snapshot
			.tokens_invalid_before
			.map(to_datetime)
			.transpose()?),
	})
}

/// Entidad `clients` -> agregado rehidratado.
pub(super) fn client_from_model(model: client::Model) -> Result<Client, DomainError> {
	let rehydrate = || -> Result<Client, DomainError> {
		Client::restore(ClientSnapshot {
			id: ClientId::parse(&model.client_id)?,
			metadata: ClientMetadata::from_primitives(metadata_from_json(&model.metadata)?)?,
			status: ClientStatus::parse(&model.status)?,
			trust_level: TrustLevel::parse(&model.trust_level)?,
			origin: RegistrationOrigin::parse(&model.registration_origin)?,
			issued_at: to_timestamp(model.issued_at),
			secret_hash: model
				.secret_hash
				.clone()
				.map(ClientSecretHash::from_bytes)
				.transpose()?,
			registration_token_hash: model
				.registration_token_hash
				.clone()
				.map(TokenHash::from_bytes)
				.transpose()?,
			tokens_invalid_before: model.tokens_invalid_before.map(to_timestamp),
		})
	};
	rehydrate().map_err(|_| corrupt_data())
}

// ---- Initial access token -------------------------------------------------

/// Agregado -> entidad lista para insertar (todos los campos definidos).
pub(super) fn token_to_active(
	token: &InitialAccessToken,
) -> Result<initial_access_token::ActiveModel, DomainError> {
	let snapshot = token.snapshot();
	Ok(initial_access_token::ActiveModel {
		id: Set(snapshot.id.as_str().to_owned()),
		token_hash: Set(snapshot.token_hash.as_bytes().to_vec()),
		issued_at: Set(to_datetime(snapshot.issued_at)?),
		expires_at: Set(to_datetime(snapshot.expires_at)?),
		used_at: Set(snapshot.used_at.map(to_datetime).transpose()?),
		revoked_at: Set(snapshot.revoked_at.map(to_datetime).transpose()?),
	})
}

/// Entidad `initial_access_tokens` -> agregado.
pub(super) fn token_from_model(
	model: initial_access_token::Model,
) -> Result<InitialAccessToken, DomainError> {
	InitialAccessToken::restore(InitialAccessTokenSnapshot {
		id: InitialAccessTokenId::parse(&model.id).map_err(|_| corrupt_data())?,
		token_hash: TokenHash::from_bytes(model.token_hash).map_err(|_| corrupt_data())?,
		issued_at: to_timestamp(model.issued_at),
		expires_at: to_timestamp(model.expires_at),
		used_at: model.used_at.map(to_timestamp),
		revoked_at: model.revoked_at.map(to_timestamp),
	})
	.map_err(|_| corrupt_data())
}
