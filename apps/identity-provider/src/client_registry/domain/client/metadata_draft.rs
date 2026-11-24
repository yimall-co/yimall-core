//! Entrada cruda de los metadatos del cliente, antes de validar.

use super::Jwks;

/// Metadatos pedidos por el integrador o el cliente, ya tipados como
/// `String`/`Vec<String>` pero sin validar. El JSON se interpreta en la
/// capa de aplicación (T4); el dominio solo recibe este borrador.
///
/// `None` significa «ausente»: `ClientMetadata::validate` aplica entonces el
/// valor por defecto del SPEC. Un cliente nunca se construye con un
/// borrador: siempre pasa por `ClientMetadata::validate`.
#[derive(Debug, Clone, Default)]
pub struct ClientMetadataDraft {
	pub redirect_uris: Option<Vec<String>>,
	pub grant_types: Option<Vec<String>>,
	pub response_types: Option<Vec<String>>,
	pub token_endpoint_auth_method: Option<String>,
	pub token_endpoint_auth_signing_alg: Option<String>,
	/// Scopes pedidos, ya separados. Una lista vacía se trata como ausente
	/// (D-24).
	pub scope: Option<Vec<String>>,
	pub application_type: Option<String>,
	pub client_name: Option<String>,
	pub contacts: Option<Vec<String>>,
	pub software_id: Option<String>,
	pub software_version: Option<String>,
	pub logo_uri: Option<String>,
	pub client_uri: Option<String>,
	pub policy_uri: Option<String>,
	pub tos_uri: Option<String>,
	pub jwks: Option<Jwks>,
	pub jwks_uri: Option<String>,
	pub id_token_signed_response_alg: Option<String>,
	pub subject_type: Option<String>,
	pub sector_identifier_uri: Option<String>,
	pub id_token_encrypted_response_alg: Option<String>,
	pub id_token_encrypted_response_enc: Option<String>,
	pub userinfo_signed_response_alg: Option<String>,
	pub userinfo_encrypted_response_alg: Option<String>,
	pub userinfo_encrypted_response_enc: Option<String>,
	pub request_object_signing_alg: Option<String>,
	pub request_object_encryption_alg: Option<String>,
	pub request_object_encryption_enc: Option<String>,
	pub request_uris: Option<Vec<String>>,
	pub post_logout_redirect_uris: Option<Vec<String>>,
}
