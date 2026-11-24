//! JWK Set público del cliente.
//!
//! Excepción documentada a la regla "el dominio no usa `serde_json`": este
//! value object necesita inspeccionar la estructura JSON del JWKS para
//! garantizar que solo contiene material público. Ningún otro tipo del
//! dominio importa `serde_json`.

use serde_json::Value;

use super::AbsoluteUrl;
use crate::shared_kernel::DomainError;

/// Miembros que solo existen en claves privadas o simétricas (RFC 7518,
/// secciones 6.2.2, 6.3.2 y 6.4).
const PRIVATE_MEMBERS: [&str; 8] = ["d", "p", "q", "dp", "dq", "qi", "oth", "k"];

/// JWK Set (RFC 7517) con claves públicas. Inmutable; no admite claves
/// privadas ni simétricas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jwks(Value);

impl Jwks {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let value = serde_json::from_str(raw)
			.map_err(|_| DomainError::invalid_client_metadata("jwks no es JSON válido"))?;
		Self::from_value(value)
	}

	pub fn from_value(value: Value) -> Result<Self, DomainError> {
		let keys = value
			.get("keys")
			.and_then(Value::as_array)
			.ok_or_else(|| invalid("jwks debe ser un objeto con un arreglo \"keys\""))?;
		if keys.is_empty() {
			return Err(invalid("jwks no contiene claves"));
		}
		keys.iter().try_for_each(validate_key)?;
		Ok(Self(value))
	}

	pub fn key_count(&self) -> usize {
		self.0["keys"].as_array().map_or(0, Vec::len)
	}

	/// Documento JSON validado.
	pub fn as_value(&self) -> &Value {
		&self.0
	}
}

fn invalid(detail: &str) -> DomainError {
	DomainError::invalid_client_metadata(detail)
}

/// Valida una clave sin reflejar su contenido en los mensajes de error.
fn validate_key(key: &Value) -> Result<(), DomainError> {
	let key = key
		.as_object()
		.ok_or_else(|| invalid("cada clave de jwks debe ser un objeto"))?;
	let kty = key
		.get("kty")
		.and_then(Value::as_str)
		.ok_or_else(|| invalid("cada clave de jwks necesita un \"kty\" de tipo texto"))?;

	if PRIVATE_MEMBERS
		.iter()
		.any(|member| key.contains_key(*member))
	{
		return Err(invalid("jwks no puede contener material de clave privada"));
	}

	let required: &[&str] = match kty {
		"RSA" => &["n", "e"],
		"EC" => &["crv", "x", "y"],
		"OKP" => &["crv", "x"],
		"oct" => return Err(invalid("jwks no admite claves simétricas (oct)")),
		_ => return Err(invalid("tipo de clave de jwks no admitido")),
	};
	let has_text = |name: &str| {
		key.get(name)
			.and_then(Value::as_str)
			.is_some_and(|v| !v.is_empty())
	};
	if !required.iter().all(|name| has_text(name)) {
		return Err(invalid("a una clave de jwks le faltan parámetros públicos"));
	}

	if let Some(usage) = key.get("use")
		&& !matches!(usage.as_str(), Some("sig" | "enc"))
	{
		return Err(invalid(
			"el miembro \"use\" de una clave debe ser sig o enc",
		));
	}
	Ok(())
}

/// Origen de las claves públicas del cliente: por valor (`jwks`) o por
/// referencia (`jwks_uri`). La exclusión mutua (FR-026) y su obligatoriedad
/// (FR-025, FR-048) las valida el agregado `Client`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JwksSource {
	Inline(Jwks),
	Uri(AbsoluteUrl),
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	const RSA_PUBLIC: &str = r#"{"keys":[{"kty":"RSA","kid":"r1","use":"sig","n":"0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx","e":"AQAB"}]}"#;
	const EC_PUBLIC: &str = r#"{"keys":[{"kty":"EC","crv":"P-256","x":"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU","y":"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"}]}"#;

	fn assert_invalid(raw: &str) {
		let error = Jwks::parse(raw).expect_err(raw);
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata),
			"{raw}"
		);
	}

	#[test]
	fn accepts_public_rsa_and_ec_keys() {
		assert_eq!(Jwks::parse(RSA_PUBLIC).unwrap().key_count(), 1);
		assert_eq!(Jwks::parse(EC_PUBLIC).unwrap().key_count(), 1);
	}

	#[test]
	fn accepts_okp_public_keys() {
		let raw = r#"{"keys":[{"kty":"OKP","crv":"Ed25519","x":"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"}]}"#;
		assert_eq!(Jwks::parse(raw).unwrap().key_count(), 1);
	}

	#[test]
	fn accepts_several_keys() {
		let raw = r#"{"keys":[
			{"kty":"EC","crv":"P-256","x":"a","y":"b"},
			{"kty":"RSA","n":"c","e":"AQAB"}
		]}"#;
		assert_eq!(Jwks::parse(raw).unwrap().key_count(), 2);
	}

	#[test]
	fn rejects_text_that_is_not_json() {
		assert_invalid("");
		assert_invalid("not json");
		assert_invalid("{");
	}

	#[test]
	fn rejects_a_document_that_is_not_a_key_set() {
		assert_invalid("[]");
		assert_invalid("{}");
		assert_invalid(r#"{"keys":"x"}"#);
		assert_invalid(r#"{"keys":[]}"#);
		assert_invalid(r#"{"keys":[1]}"#);
		assert_invalid(r#"{"keys":[{}]}"#);
	}

	#[test]
	fn rejects_unknown_or_missing_key_types() {
		assert_invalid(r#"{"keys":[{"kty":"FOO"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":1}]}"#);
	}

	#[test]
	fn rejects_symmetric_keys_because_they_are_secret_material() {
		assert_invalid(r#"{"keys":[{"kty":"oct","k":"GawgguFyGrWKav7AX4VKUg"}]}"#);
	}

	#[test]
	fn rejects_private_rsa_members() {
		for member in ["d", "p", "q", "dp", "dq", "qi", "oth"] {
			let raw = format!(r#"{{"keys":[{{"kty":"RSA","n":"c","e":"AQAB","{member}":"x"}}]}}"#);
			assert_invalid(&raw);
		}
	}

	#[test]
	fn rejects_private_ec_and_okp_members() {
		assert_invalid(r#"{"keys":[{"kty":"EC","crv":"P-256","x":"a","y":"b","d":"s"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"OKP","crv":"Ed25519","x":"a","d":"s"}]}"#);
	}

	#[test]
	fn rejects_a_private_key_hidden_among_public_ones() {
		let raw = r#"{"keys":[
			{"kty":"EC","crv":"P-256","x":"a","y":"b"},
			{"kty":"RSA","n":"c","e":"AQAB","d":"secreto"}
		]}"#;
		assert_invalid(raw);
	}

	#[test]
	fn rejects_keys_missing_their_public_parameters() {
		assert_invalid(r#"{"keys":[{"kty":"RSA","e":"AQAB"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"RSA","n":"c"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"EC","crv":"P-256","x":"a"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"EC","x":"a","y":"b"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"OKP","crv":"Ed25519"}]}"#);
	}

	#[test]
	fn rejects_parameters_with_the_wrong_json_type() {
		assert_invalid(r#"{"keys":[{"kty":"RSA","n":1,"e":"AQAB"}]}"#);
	}

	#[test]
	fn validates_the_optional_use_member() {
		assert_eq!(
			Jwks::parse(r#"{"keys":[{"kty":"RSA","use":"enc","n":"c","e":"AQAB"}]}"#)
				.unwrap()
				.key_count(),
			1
		);
		assert_invalid(r#"{"keys":[{"kty":"RSA","use":"other","n":"c","e":"AQAB"}]}"#);
		assert_invalid(r#"{"keys":[{"kty":"RSA","use":1,"n":"c","e":"AQAB"}]}"#);
	}

	#[test]
	fn from_value_applies_the_same_validation() {
		let value: serde_json::Value = serde_json::from_str(RSA_PUBLIC).unwrap();
		let jwks = Jwks::from_value(value.clone()).unwrap();
		assert_eq!(jwks.as_value(), &value);
		let private: serde_json::Value = serde_json::from_str(
			r#"{"keys":[{"kty":"EC","crv":"P-256","x":"a","y":"b","d":"s"}]}"#,
		)
		.unwrap();
		assert!(Jwks::from_value(private).is_err());
	}

	#[test]
	fn equality_is_by_value() {
		assert_eq!(
			Jwks::parse(RSA_PUBLIC).unwrap(),
			Jwks::parse(RSA_PUBLIC).unwrap()
		);
		assert_ne!(
			Jwks::parse(RSA_PUBLIC).unwrap(),
			Jwks::parse(EC_PUBLIC).unwrap()
		);
	}

	#[test]
	fn source_is_either_inline_or_uri() {
		let inline = JwksSource::Inline(Jwks::parse(RSA_PUBLIC).unwrap());
		let uri = JwksSource::Uri(
			crate::client_registry::domain::AbsoluteUrl::parse("https://a.co/jwks.json").unwrap(),
		);
		assert_ne!(inline, uri);
		assert!(matches!(inline, JwksSource::Inline(_)));
		assert!(matches!(uri, JwksSource::Uri(_)));
	}
}
