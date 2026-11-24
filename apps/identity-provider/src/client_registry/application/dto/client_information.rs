//! Respuesta de registro y de gestión del cliente (RFC 7591 sección 3.2.1,
//! RFC 7592 sección 3).

use serde_json::{Map, Value};

use crate::client_registry::application::ports::{ClientSecret, RegistrationAccessToken};
use crate::client_registry::application::queries::{ClientMetadataView, EncryptionView};
use crate::client_registry::domain::{Client, ClientId};
use crate::shared_kernel::Timestamp;

/// Información del cliente que se devuelve al registrarlo, leerlo o
/// actualizarlo.
///
/// Los valores en claro viajan en tipos opacos con `Debug` redactado
/// (NFR-003) y solo existen cuando corresponde entregarlos:
/// - `registration_access_token`: al registrar y al actualizar (FR-002,
///   FR-061), nunca en una lectura.
/// - `client_secret`: al registrar (FR-003) y cuando una actualización pasa
///   a un método con secreto (FR-062). Nunca en lecturas (FR-056, NFR-002).
#[derive(Debug)]
pub struct ClientInformation {
	client_id: ClientId,
	issued_at: Timestamp,
	registration_client_uri: String,
	registration_access_token: Option<RegistrationAccessToken>,
	client_secret: Option<ClientSecret>,
	metadata: ClientMetadataView,
}

impl ClientInformation {
	/// Compone la respuesta para `client` con los metadatos que tiene
	/// registrados ahora.
	pub fn new(
		client: &Client,
		registration_client_uri: String,
		registration_access_token: Option<RegistrationAccessToken>,
		client_secret: Option<ClientSecret>,
	) -> Self {
		Self {
			client_id: client.id().clone(),
			issued_at: client.issued_at(),
			registration_client_uri,
			registration_access_token,
			client_secret,
			metadata: ClientMetadataView::from_metadata(client.metadata()),
		}
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}

	pub fn registration_client_uri(&self) -> &str {
		&self.registration_client_uri
	}

	/// Token nuevo en claro, si esta respuesta lo entrega.
	pub fn registration_access_token(&self) -> Option<&RegistrationAccessToken> {
		self.registration_access_token.as_ref()
	}

	/// Secreto nuevo en claro, si esta respuesta lo entrega.
	pub fn client_secret(&self) -> Option<&ClientSecret> {
		self.client_secret.as_ref()
	}

	pub fn metadata(&self) -> &ClientMetadataView {
		&self.metadata
	}

	/// Cuerpo JSON de la respuesta.
	///
	/// Incluye siempre `client_id`, `client_id_issued_at`,
	/// `registration_client_uri`, los `grant_types`, los `response_types`
	/// (pueden ser `[]`), el método de autenticación, el tipo de aplicación,
	/// el algoritmo del ID token y `subject_type`. Los metadatos opcionales
	/// solo aparecen si están registrados; `scope` se omite si quedó vacío
	/// (D-7) y las listas opcionales vacías también.
	pub fn to_json(&self) -> Value {
		let mut out = Map::new();
		let text = |value: &str| Value::String(value.to_owned());
		out.insert("client_id".into(), text(self.client_id.as_str()));
		out.insert(
			"client_id_issued_at".into(),
			self.issued_at.epoch_secs().into(),
		);
		if let Some(token) = &self.registration_access_token {
			out.insert("registration_access_token".into(), text(token.expose()));
		}
		out.insert(
			"registration_client_uri".into(),
			text(&self.registration_client_uri),
		);
		if let Some(secret) = &self.client_secret {
			out.insert("client_secret".into(), text(secret.expose()));
			// BR-007: el secreto no expira.
			out.insert("client_secret_expires_at".into(), 0.into());
		}
		insert_metadata(&mut out, &self.metadata);
		Value::Object(out)
	}
}

/// Objeto JSON de la respuesta con las reglas de omisión de los metadatos.
struct Body<'a>(&'a mut Map<String, Value>);

impl Body<'_> {
	fn put(&mut self, name: &str, value: Value) {
		self.0.insert(name.to_owned(), value);
	}

	fn text(&mut self, name: &str, value: &str) {
		self.put(name, Value::String(value.to_owned()));
	}

	/// Solo si el metadato está registrado.
	fn optional_text(&mut self, name: &str, value: Option<&String>) {
		if let Some(value) = value {
			self.text(name, value);
		}
	}

	fn list(&mut self, name: &str, items: &[String]) {
		self.put(name, Value::from(items.to_vec()));
	}

	/// Solo si la lista tiene elementos.
	fn non_empty_list(&mut self, name: &str, items: &[String]) {
		if !items.is_empty() {
			self.list(name, items);
		}
	}

	fn encryption(&mut self, prefix: &str, encryption: Option<&EncryptionView>) {
		if let Some(encryption) = encryption {
			self.text(&format!("{prefix}_alg"), &encryption.alg);
			self.text(&format!("{prefix}_enc"), &encryption.enc);
		}
	}
}

/// Los metadatos registrados con los nombres y las reglas de omisión de la
/// respuesta de registro, para las vistas de administración (FR-074), de modo
/// que ambas lean igual.
pub fn metadata_to_json(metadata: &ClientMetadataView) -> Value {
	let mut out = Map::new();
	insert_metadata(&mut out, metadata);
	Value::Object(out)
}

fn insert_metadata(out: &mut Map<String, Value>, metadata: &ClientMetadataView) {
	let mut body = Body(out);
	body.non_empty_list("redirect_uris", &metadata.redirect_uris);
	body.list("grant_types", &metadata.grant_types);
	body.list("response_types", &metadata.response_types);
	body.text(
		"token_endpoint_auth_method",
		&metadata.token_endpoint_auth_method,
	);
	body.optional_text(
		"token_endpoint_auth_signing_alg",
		metadata.token_endpoint_auth_signing_alg.as_ref(),
	);
	if !metadata.scope.is_empty() {
		body.text("scope", &metadata.scope);
	}
	body.text("application_type", &metadata.application_type);
	body.optional_text("client_name", metadata.client_name.as_ref());
	body.non_empty_list("contacts", &metadata.contacts);
	body.optional_text("software_id", metadata.software_id.as_ref());
	body.optional_text("software_version", metadata.software_version.as_ref());
	body.optional_text("logo_uri", metadata.logo_uri.as_ref());
	body.optional_text("client_uri", metadata.client_uri.as_ref());
	body.optional_text("policy_uri", metadata.policy_uri.as_ref());
	body.optional_text("tos_uri", metadata.tos_uri.as_ref());
	if let Some(jwks) = &metadata.jwks {
		body.put("jwks", jwks.clone());
	}
	body.optional_text("jwks_uri", metadata.jwks_uri.as_ref());
	body.text(
		"id_token_signed_response_alg",
		&metadata.id_token_signed_response_alg,
	);
	body.encryption(
		"id_token_encrypted_response",
		metadata.id_token_encryption.as_ref(),
	);
	body.text("subject_type", &metadata.subject_type);
	body.optional_text(
		"sector_identifier_uri",
		metadata.sector_identifier_uri.as_ref(),
	);
	body.optional_text(
		"userinfo_signed_response_alg",
		metadata.userinfo_signed_response_alg.as_ref(),
	);
	body.encryption(
		"userinfo_encrypted_response",
		metadata.userinfo_encryption.as_ref(),
	);
	body.optional_text(
		"request_object_signing_alg",
		metadata.request_object_signing_alg.as_ref(),
	);
	body.encryption(
		"request_object_encryption",
		metadata.request_object_encryption.as_ref(),
	);
	body.non_empty_list("request_uris", &metadata.request_uris);
	body.non_empty_list(
		"post_logout_redirect_uris",
		&metadata.post_logout_redirect_uris,
	);
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::RegistrationOrigin;
	use crate::client_registry::domain::client::test_support::{
		native_public_draft, register_with,
	};
	use serde_json::json;

	fn information(secret: Option<&str>, token: Option<&str>) -> ClientInformation {
		let client = register_with(native_public_draft(), RegistrationOrigin::Open);
		ClientInformation::new(
			&client,
			format!("https://idp.trucker.co/register/{}", client.id()),
			token.map(|t| RegistrationAccessToken::new(t.to_owned())),
			secret.map(|s| ClientSecret::new(s.to_owned())),
		)
	}

	// FR-002: la respuesta lleva identificador, instante, token y URI de gestión
	#[test]
	fn fr002_the_body_carries_id_issue_time_token_and_management_uri() {
		let info = information(None, Some("rat-1"));
		let json = info.to_json();
		assert_eq!(json["client_id"], info.client_id().as_str());
		assert_eq!(json["registration_access_token"], "rat-1");
		assert_eq!(json["client_id_issued_at"], 1000);
		assert_eq!(
			json["registration_client_uri"],
			format!("https://idp.trucker.co/register/{}", info.client_id())
		);
	}

	// FR-003 / FR-056: el secreto solo aparece si se entrega, con expiración 0
	#[test]
	fn fr003_fr056_the_secret_appears_only_when_delivered() {
		let without = information(None, None).to_json();
		assert!(without.get("client_secret").is_none());
		assert!(without.get("client_secret_expires_at").is_none());
		assert!(without.get("registration_access_token").is_none());

		let with = information(Some("s3"), Some("r1")).to_json();
		assert_eq!(with["client_secret"], "s3");
		assert_eq!(with["client_secret_expires_at"], 0);
	}

	// D-7: sin scopes efectivos se omite `scope`; las listas opcionales vacías también
	#[test]
	fn d7_empty_optional_members_are_omitted() {
		let json = information(None, None).to_json();
		assert!(json.get("contacts").is_none());
		assert!(json.get("request_uris").is_none());
		assert_eq!(json["response_types"], json!(["code"]));
	}

	// NFR-003: el Debug de la respuesta no muestra los valores en claro
	#[test]
	fn nfr003_debug_does_not_show_plaintext_values() {
		let rendered = format!("{:?}", information(Some("s3cr3t-unico"), Some("rat-unico")));
		assert!(!rendered.contains("s3cr3t-unico"), "{rendered}");
		assert!(!rendered.contains("rat-unico"), "{rendered}");
	}
}
