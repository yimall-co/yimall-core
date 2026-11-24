//! Forma primitiva de los metadatos, para la persistencia (D-36).
//!
//! Es el contrato entre el dominio y los adaptadores de almacenamiento:
//! `ClientMetadata::to_primitives` extrae el estado y
//! `ClientMetadata::from_primitives` lo reconstruye **sin reaplicar las
//! políticas** (catálogo de scopes, `AlgorithmPolicy`, origen, reglas por
//! tipo de aplicación): confía en lo que el dominio ya validó al guardarlo y
//! solo exige que cada valor sea estructuralmente válido.
//!
//! El esquema de almacenamiento (columnas, JSON) se decide en
//! infraestructura; este tipo no sabe de él.

use serde_json::Value;

/// Par `alg`/`enc` de cifrado en su forma primitiva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionPrimitives {
	pub alg: String,
	pub enc: String,
}

/// Todos los metadatos de un cliente como valores primitivos. Los campos
/// opcionales ausentes son `None`; las listas ausentes, vacías.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientMetadataPrimitives {
	pub redirect_uris: Vec<String>,
	pub grant_types: Vec<String>,
	pub response_types: Vec<String>,
	pub token_endpoint_auth_method: String,
	pub token_endpoint_auth_signing_alg: Option<String>,
	/// Un scope por elemento.
	pub scope: Vec<String>,
	pub application_type: String,
	pub client_name: Option<String>,
	pub contacts: Vec<String>,
	pub software_id: Option<String>,
	pub software_version: Option<String>,
	pub logo_uri: Option<String>,
	pub client_uri: Option<String>,
	pub policy_uri: Option<String>,
	pub tos_uri: Option<String>,
	/// JWK Set en línea; excluyente con `jwks_uri`.
	pub jwks: Option<Value>,
	pub jwks_uri: Option<String>,
	pub id_token_signed_response_alg: String,
	pub subject_type: String,
	pub sector_identifier_uri: Option<String>,
	pub id_token_encryption: Option<EncryptionPrimitives>,
	pub userinfo_signed_response_alg: Option<String>,
	pub userinfo_encryption: Option<EncryptionPrimitives>,
	pub request_object_signing_alg: Option<String>,
	pub request_object_encryption: Option<EncryptionPrimitives>,
	pub request_uris: Vec<String>,
	pub post_logout_redirect_uris: Vec<String>,
}
