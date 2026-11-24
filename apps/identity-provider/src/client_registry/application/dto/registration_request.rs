//! Parser del cuerpo JSON de una solicitud de registro o de actualización.

use serde_json::{Map, Value};

use crate::client_registry::application::ports::ClientSecret;
use crate::client_registry::domain::{ClientMetadataDraft, Jwks};
use crate::shared_kernel::DomainError;

/// Solicitud de registro (RFC 7591) o de actualización (RFC 7592) ya
/// interpretada: el borrador de metadatos sin validar y los dos campos que
/// solo importan en una actualización (FR-059, FR-060).
///
/// Interpretar el JSON es de esta capa; las reglas de negocio de cada
/// metadato las valida el dominio (`ClientMetadata::validate`).
#[derive(Debug)]
pub struct RegistrationRequest {
	draft: ClientMetadataDraft,
	client_id: Option<String>,
	/// Con `Debug` redactado (NFR-003).
	client_secret: Option<ClientSecret>,
}

impl RegistrationRequest {
	/// Interpreta el cuerpo de la solicitud.
	///
	/// - Un cuerpo que no sea un objeto JSON válido es
	///   `invalid_client_metadata` (FR-012).
	/// - Un `software_statement` presente es `invalid_software_statement`
	///   (FR-014).
	/// - Un metadato con el tipo JSON equivocado es `invalid_client_metadata`.
	/// - `null` equivale a ausente.
	/// - Los metadatos desconocidos, también los que llevan etiqueta de idioma
	///   (`client_name#es`), y los campos de solo respuesta se ignoran
	///   (FR-013, BR-020).
	/// - `scope` es una cadena separada por espacios; vacía equivale a
	///   ausente (D-24).
	pub fn parse(body: &[u8]) -> Result<Self, DomainError> {
		let value: Value = serde_json::from_slice(body).map_err(|_| {
			DomainError::invalid_client_metadata("FR-012: el cuerpo no es JSON válido")
		})?;
		let Value::Object(fields) = value else {
			return Err(DomainError::invalid_client_metadata(
				"FR-012: el cuerpo debe ser un objeto JSON",
			));
		};
		let fields = Fields(fields);
		// FR-014: se decide antes de interpretar el resto de campos.
		if fields.is_present("software_statement") {
			return Err(DomainError::invalid_software_statement(
				"FR-014: los software statements no están soportados",
			));
		}
		Ok(Self {
			client_id: fields.string("client_id")?,
			client_secret: fields.string("client_secret")?.map(ClientSecret::new),
			draft: fields.into_draft()?,
		})
	}

	/// Metadatos pedidos, sin validar.
	pub fn draft(&self) -> &ClientMetadataDraft {
		&self.draft
	}

	/// Consume la solicitud y entrega el borrador de metadatos.
	pub fn into_draft(self) -> ClientMetadataDraft {
		self.draft
	}

	/// `client_id` enviado por el cliente (solo relevante en una
	/// actualización, FR-059).
	pub fn client_id(&self) -> Option<&str> {
		self.client_id.as_deref()
	}

	/// `client_secret` enviado por el cliente (solo relevante en una
	/// actualización, FR-060).
	pub fn client_secret(&self) -> Option<&ClientSecret> {
		self.client_secret.as_ref()
	}
}

/// Acceso tipado a los campos del objeto JSON.
struct Fields(Map<String, Value>);

impl Fields {
	fn is_present(&self, name: &str) -> bool {
		self.0.get(name).is_some_and(|value| !value.is_null())
	}

	fn get(&self, name: &str) -> Option<&Value> {
		self.0.get(name).filter(|value| !value.is_null())
	}

	fn string(&self, name: &str) -> Result<Option<String>, DomainError> {
		self.get(name)
			.map(|value| {
				value.as_str().map(str::to_owned).ok_or_else(|| {
					DomainError::invalid_client_metadata(format!("{name} debe ser un texto"))
				})
			})
			.transpose()
	}

	fn strings(&self, name: &str) -> Result<Option<Vec<String>>, DomainError> {
		let wrong_type =
			|| DomainError::invalid_client_metadata(format!("{name} debe ser una lista de textos"));
		self.get(name)
			.map(|value| {
				value
					.as_array()
					.ok_or_else(wrong_type)?
					.iter()
					.map(|item| item.as_str().map(str::to_owned).ok_or_else(wrong_type))
					.collect()
			})
			.transpose()
	}

	/// `scope` separado por espacios; vacío equivale a ausente (D-24).
	fn scope(&self) -> Result<Option<Vec<String>>, DomainError> {
		Ok(self
			.string("scope")?
			.map(|raw| {
				raw.split_whitespace()
					.map(str::to_owned)
					.collect::<Vec<_>>()
			})
			.filter(|scopes| !scopes.is_empty()))
	}

	fn jwks(&self) -> Result<Option<Jwks>, DomainError> {
		self.get("jwks")
			.map(|value| Jwks::from_value(value.clone()))
			.transpose()
	}

	fn into_draft(self) -> Result<ClientMetadataDraft, DomainError> {
		Ok(ClientMetadataDraft {
			redirect_uris: self.strings("redirect_uris")?,
			grant_types: self.strings("grant_types")?,
			response_types: self.strings("response_types")?,
			token_endpoint_auth_method: self.string("token_endpoint_auth_method")?,
			token_endpoint_auth_signing_alg: self.string("token_endpoint_auth_signing_alg")?,
			scope: self.scope()?,
			application_type: self.string("application_type")?,
			client_name: self.string("client_name")?,
			contacts: self.strings("contacts")?,
			software_id: self.string("software_id")?,
			software_version: self.string("software_version")?,
			logo_uri: self.string("logo_uri")?,
			client_uri: self.string("client_uri")?,
			policy_uri: self.string("policy_uri")?,
			tos_uri: self.string("tos_uri")?,
			jwks: self.jwks()?,
			jwks_uri: self.string("jwks_uri")?,
			id_token_signed_response_alg: self.string("id_token_signed_response_alg")?,
			subject_type: self.string("subject_type")?,
			sector_identifier_uri: self.string("sector_identifier_uri")?,
			id_token_encrypted_response_alg: self.string("id_token_encrypted_response_alg")?,
			id_token_encrypted_response_enc: self.string("id_token_encrypted_response_enc")?,
			userinfo_signed_response_alg: self.string("userinfo_signed_response_alg")?,
			userinfo_encrypted_response_alg: self.string("userinfo_encrypted_response_alg")?,
			userinfo_encrypted_response_enc: self.string("userinfo_encrypted_response_enc")?,
			request_object_signing_alg: self.string("request_object_signing_alg")?,
			request_object_encryption_alg: self.string("request_object_encryption_alg")?,
			request_object_encryption_enc: self.string("request_object_encryption_enc")?,
			request_uris: self.strings("request_uris")?,
			post_logout_redirect_uris: self.strings("post_logout_redirect_uris")?,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;
	use serde_json::json;

	fn parse(value: Value) -> Result<RegistrationRequest, DomainError> {
		RegistrationRequest::parse(value.to_string().as_bytes())
	}

	fn kind(error: DomainError) -> Option<ArgumentKind> {
		error.argument_kind()
	}

	// FR-012: lo que no es un objeto JSON válido es invalid_client_metadata
	#[test]
	fn fr012_anything_but_a_json_object_is_invalid_client_metadata() {
		for body in [&b""[..], b"{", b"[]", b"null", b"3", b"\"x\"", &[0xff][..]] {
			let error = RegistrationRequest::parse(body).unwrap_err();
			assert_eq!(kind(error), Some(ArgumentKind::InvalidClientMetadata));
		}
	}

	// FR-013, BR-020: lo desconocido y las etiquetas de idioma no pasan al borrador
	#[test]
	fn fr013_br020_unknown_and_language_tagged_members_are_ignored() {
		let request = parse(json!({
			"client_name": "Panel",
			"client_name#es": "Panel en español",
			"color_favorito": "azul",
		}))
		.unwrap();
		assert_eq!(request.draft().client_name.as_deref(), Some("Panel"));
	}

	// FR-014: software_statement → invalid_software_statement; null = ausente
	#[test]
	fn fr014_a_software_statement_is_rejected_but_null_is_absent() {
		let error = parse(json!({ "software_statement": "a.b.c" })).unwrap_err();
		assert_eq!(kind(error), Some(ArgumentKind::InvalidSoftwareStatement));
		assert!(parse(json!({ "software_statement": null })).is_ok());
	}

	// FR-012: tipos JSON equivocados
	#[test]
	fn a_wrongly_typed_member_is_invalid_client_metadata() {
		for body in [
			json!({ "grant_types": "authorization_code" }),
			json!({ "grant_types": ["a", 1] }),
			json!({ "client_name": ["x"] }),
			json!({ "scope": 1 }),
			json!({ "client_id": 1 }),
			json!({ "client_secret": {} }),
			json!({ "jwks": "x" }),
			json!({ "jwks": {} }),
		] {
			let error = parse(body).unwrap_err();
			assert_eq!(kind(error), Some(ArgumentKind::InvalidClientMetadata));
		}
	}

	// null equivale a ausente
	#[test]
	fn null_members_are_absent() {
		let request =
			parse(json!({ "grant_types": null, "client_name": null, "jwks": null })).unwrap();
		assert!(request.draft().grant_types.is_none());
		assert!(request.draft().client_name.is_none());
		assert!(request.draft().jwks.is_none());
	}

	// D-24: scope es una cadena separada por espacios; vacía = ausente
	#[test]
	fn d24_scope_is_split_on_whitespace_and_empty_means_absent() {
		let request = parse(json!({ "scope": "  openid   email\tprofile " })).unwrap();
		assert_eq!(
			request.draft().scope,
			Some(vec![
				"openid".to_owned(),
				"email".to_owned(),
				"profile".to_owned()
			])
		);
		assert!(
			parse(json!({ "scope": "" }))
				.unwrap()
				.draft()
				.scope
				.is_none()
		);
		assert!(
			parse(json!({ "scope": "  " }))
				.unwrap()
				.draft()
				.scope
				.is_none()
		);
	}

	// FR-059, FR-060: client_id y client_secret se conservan para la actualización
	#[test]
	fn fr059_fr060_the_identity_claims_are_kept() {
		let request = parse(json!({ "client_id": "abc", "client_secret": "s3cr3t" })).unwrap();
		assert_eq!(request.client_id(), Some("abc"));
		assert_eq!(
			request.client_secret().map(ClientSecret::expose),
			Some("s3cr3t")
		);
		let empty = parse(json!({})).unwrap();
		assert!(empty.client_id().is_none() && empty.client_secret().is_none());
	}

	// NFR-003: el Debug no muestra el client_secret
	#[test]
	fn nfr003_debug_does_not_show_the_client_secret() {
		let request = parse(json!({ "client_secret": "s3cr3t-unico" })).unwrap();
		assert!(!format!("{request:?}").contains("s3cr3t-unico"));
	}

	// FR-025: jwks se interpreta con Jwks::from_value
	#[test]
	fn jwks_is_parsed_into_a_value_object() {
		let jwks = json!({ "keys": [{ "kty": "RSA", "n": "sXchDaQebHnPiGvyDOAT4saGEUetSyo9", "e": "AQAB" }] });
		let request = parse(json!({ "jwks": jwks })).unwrap();
		assert_eq!(request.draft().jwks.as_ref().map(Jwks::key_count), Some(1));
	}

	// Todos los campos de listas se interpretan como listas de textos
	#[test]
	fn list_members_are_read_as_lists_of_strings() {
		let request = parse(json!({
			"redirect_uris": ["https://a.co/cb"],
			"contacts": ["a@b.co"],
			"request_uris": ["https://a.co/r"],
			"post_logout_redirect_uris": ["https://a.co/out"],
			"response_types": [],
		}))
		.unwrap();
		let draft = request.draft();
		assert_eq!(draft.redirect_uris.as_deref().map(<[String]>::len), Some(1));
		assert_eq!(draft.contacts.as_deref().map(<[String]>::len), Some(1));
		assert_eq!(draft.request_uris.as_deref().map(<[String]>::len), Some(1));
		assert_eq!(
			draft
				.post_logout_redirect_uris
				.as_deref()
				.map(<[String]>::len),
			Some(1)
		);
		assert_eq!(draft.response_types, Some(Vec::new()));
	}
}
