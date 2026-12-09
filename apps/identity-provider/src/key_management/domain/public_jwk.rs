//! Parte pública de una clave como JWK (RFC 7517) y su huella (RFC 7638).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::{Algorithm, KeyType};
use crate::shared_kernel::DomainError;

/// Bytes del módulo RSA de 2048 bits (BR-003).
const RSA_MODULUS_LEN: usize = 256;
/// Bytes de una coordenada de P-256 o de una clave pública Ed25519.
const COORDINATE_LEN: usize = 32;

/// JWK público de una clave del Identity Provider. Solo existen las tres
/// combinaciones válidas (FR-004): RSA de 2048 bits, EC P-256 y OKP Ed25519.
/// Los componentes se guardan en base64url sin relleno, tal como los define
/// la RFC. Es inmutable y **nunca** lleva parámetros privados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicJwk {
	Rsa { n: String, e: String },
	EcP256 { x: String, y: String },
	OkpEd25519 { x: String },
}

fn encode(bytes: &[u8]) -> String {
	URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodifica un componente base64url exigiendo la forma canónica.
fn decode(raw: &str) -> Result<Vec<u8>, DomainError> {
	let bytes = URL_SAFE_NO_PAD
		.decode(raw)
		.map_err(|_| DomainError::invalid_key("componente JWK no es base64url"))?;
	if encode(&bytes) != raw {
		return Err(DomainError::invalid_key("componente JWK no es canónico"));
	}
	Ok(bytes)
}

fn exact(raw: &str, len: usize, what: &str) -> Result<(), DomainError> {
	if decode(raw)?.len() == len {
		Ok(())
	} else {
		Err(DomainError::invalid_key(format!(
			"{what} no tiene el tamaño esperado"
		)))
	}
}

impl PublicJwk {
	/// RSA de 2048 bits: `n` de 256 bytes con el bit alto activo y `e`
	/// impar sin ceros a la izquierda.
	pub fn rsa(n: &[u8], e: &[u8]) -> Result<Self, DomainError> {
		Self::rsa_from_encoded(encode(n), encode(e))
	}

	pub fn ec_p256(x: &[u8], y: &[u8]) -> Result<Self, DomainError> {
		let (x, y) = (encode(x), encode(y));
		exact(&x, COORDINATE_LEN, "x")?;
		exact(&y, COORDINATE_LEN, "y")?;
		Ok(Self::EcP256 { x, y })
	}

	pub fn okp_ed25519(x: &[u8]) -> Result<Self, DomainError> {
		let x = encode(x);
		exact(&x, COORDINATE_LEN, "x")?;
		Ok(Self::OkpEd25519 { x })
	}

	fn rsa_from_encoded(n: String, e: String) -> Result<Self, DomainError> {
		let modulus = decode(&n)?;
		if modulus.len() != RSA_MODULUS_LEN || modulus[0] & 0x80 == 0 {
			return Err(DomainError::invalid_key(
				"el módulo RSA debe ser de 2048 bits (BR-003)",
			));
		}
		let exponent = decode(&e)?;
		if exponent.first().is_none_or(|b| *b == 0) || exponent.last().is_none_or(|b| b % 2 == 0) {
			return Err(DomainError::invalid_key("exponente RSA inválido"));
		}
		Ok(Self::Rsa { n, e })
	}

	/// Rehidrata desde el objeto JSON de un JWK (`kty`, `crv` y componentes).
	/// Rechaza cualquier miembro desconocido: en particular los parámetros
	/// privados (`d`, `p`, `q`, `dp`, `dq`, `qi`).
	pub fn from_json(value: &Value) -> Result<Self, DomainError> {
		let object = value
			.as_object()
			.ok_or_else(|| DomainError::invalid_key("el JWK debe ser un objeto"))?;
		let text = |name: &str| -> Result<String, DomainError> {
			object
				.get(name)
				.and_then(Value::as_str)
				.map(str::to_owned)
				.ok_or_else(|| DomainError::invalid_key("falta un miembro del JWK"))
		};
		let only = |names: &[&str]| -> Result<(), DomainError> {
			if object.len() == names.len() && names.iter().all(|n| object.contains_key(*n)) {
				Ok(())
			} else {
				Err(DomainError::invalid_key("miembros inesperados en el JWK"))
			}
		};
		match text("kty")?.as_str() {
			"RSA" => {
				only(&["kty", "n", "e"])?;
				Self::rsa_from_encoded(text("n")?, text("e")?)
			}
			"EC" => {
				only(&["kty", "crv", "x", "y"])?;
				if text("crv")? != "P-256" {
					return Err(DomainError::invalid_key("curva EC no admitida"));
				}
				let (x, y) = (text("x")?, text("y")?);
				exact(&x, COORDINATE_LEN, "x")?;
				exact(&y, COORDINATE_LEN, "y")?;
				Ok(Self::EcP256 { x, y })
			}
			"OKP" => {
				only(&["kty", "crv", "x"])?;
				if text("crv")? != "Ed25519" {
					return Err(DomainError::invalid_key("curva OKP no admitida"));
				}
				let x = text("x")?;
				exact(&x, COORDINATE_LEN, "x")?;
				Ok(Self::OkpEd25519 { x })
			}
			_ => Err(DomainError::invalid_key("`kty` no admitido")),
		}
	}

	/// El JWK como objeto JSON (sin `kid`, `use` ni `alg`: los añade quien
	/// publica).
	pub fn to_json(&self) -> Value {
		match self {
			Self::Rsa { n, e } => json!({"kty": "RSA", "n": n, "e": e}),
			Self::EcP256 { x, y } => json!({"kty": "EC", "crv": "P-256", "x": x, "y": y}),
			Self::OkpEd25519 { x } => json!({"kty": "OKP", "crv": "Ed25519", "x": x}),
		}
	}

	pub fn key_type(&self) -> KeyType {
		match self {
			Self::Rsa { .. } => KeyType::Rsa,
			Self::EcP256 { .. } => KeyType::Ec,
			Self::OkpEd25519 { .. } => KeyType::Okp,
		}
	}

	pub fn curve(&self) -> Option<&'static str> {
		match self {
			Self::Rsa { .. } => None,
			Self::EcP256 { .. } => Some("P-256"),
			Self::OkpEd25519 { .. } => Some("Ed25519"),
		}
	}

	/// ¿Es una clave válida para este algoritmo (BR-003)?
	pub fn is_valid_for(&self, algorithm: Algorithm) -> bool {
		self.key_type() == algorithm.key_type() && self.curve() == algorithm.curve()
	}

	/// JSON canónico de la huella (RFC 7638, sección 3.2): solo los miembros
	/// requeridos, en orden lexicográfico, sin espacios. Los valores son
	/// base64url o constantes, así que no necesitan escape.
	pub(super) fn thumbprint_input(&self) -> String {
		match self {
			Self::Rsa { n, e } => format!(r#"{{"e":"{e}","kty":"RSA","n":"{n}"}}"#),
			Self::EcP256 { x, y } => {
				format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#)
			}
			Self::OkpEd25519 { x } => format!(r#"{{"crv":"Ed25519","kty":"OKP","x":"{x}"}}"#),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	pub(crate) fn rsa_modulus() -> Vec<u8> {
		let mut n = vec![0xAB; RSA_MODULUS_LEN];
		n[0] = 0xC1;
		n
	}

	#[test]
	fn builds_each_valid_combination() {
		let rsa = PublicJwk::rsa(&rsa_modulus(), &[1, 0, 1]).unwrap();
		assert_eq!(rsa.key_type(), KeyType::Rsa);
		assert!(rsa.is_valid_for(Algorithm::Rs256));
		assert!(rsa.is_valid_for(Algorithm::RsaOaep));
		assert!(rsa.is_valid_for(Algorithm::RsaOaep256));
		assert!(!rsa.is_valid_for(Algorithm::Es256));
		let ec = PublicJwk::ec_p256(&[3; 32], &[4; 32]).unwrap();
		assert!(ec.is_valid_for(Algorithm::Es256));
		assert!(!ec.is_valid_for(Algorithm::EdDsa));
		let okp = PublicJwk::okp_ed25519(&[5; 32]).unwrap();
		assert!(okp.is_valid_for(Algorithm::EdDsa));
		assert!(!okp.is_valid_for(Algorithm::Rs256));
	}

	// BR-003: solo RSA de 2048 bits
	#[test]
	fn rejects_rsa_keys_that_are_not_2048_bits() {
		assert!(PublicJwk::rsa(&[0xFF; 128], &[1, 0, 1]).is_err());
		assert!(PublicJwk::rsa(&[0xFF; 384], &[1, 0, 1]).is_err());
		// 256 bytes pero con el bit alto apagado: en realidad < 2048 bits
		assert!(PublicJwk::rsa(&[0x01; 256], &[1, 0, 1]).is_err());
		// exponente par o con ceros a la izquierda
		assert!(PublicJwk::rsa(&rsa_modulus(), &[1, 0, 0]).is_err());
		assert!(PublicJwk::rsa(&rsa_modulus(), &[0, 1, 0, 1]).is_err());
		assert!(PublicJwk::rsa(&rsa_modulus(), &[]).is_err());
	}

	#[test]
	fn rejects_coordinates_of_the_wrong_size() {
		assert!(PublicJwk::ec_p256(&[1; 31], &[2; 32]).is_err());
		assert!(PublicJwk::ec_p256(&[1; 32], &[2; 33]).is_err());
		assert!(PublicJwk::okp_ed25519(&[1; 31]).is_err());
	}

	#[test]
	fn json_round_trips() {
		for jwk in [
			PublicJwk::rsa(&rsa_modulus(), &[1, 0, 1]).unwrap(),
			PublicJwk::ec_p256(&[3; 32], &[4; 32]).unwrap(),
			PublicJwk::okp_ed25519(&[5; 32]).unwrap(),
		] {
			assert_eq!(PublicJwk::from_json(&jwk.to_json()).unwrap(), jwk);
		}
	}

	// FR-032: un JWK con parámetros privados se rechaza al rehidratar
	#[test]
	fn rejects_private_parameters_and_unknown_members() {
		let mut rsa = PublicJwk::rsa(&rsa_modulus(), &[1, 0, 1])
			.unwrap()
			.to_json();
		rsa["d"] = Value::String("AQAB".into());
		assert!(PublicJwk::from_json(&rsa).is_err());
		let mut okp = PublicJwk::okp_ed25519(&[5; 32]).unwrap().to_json();
		okp["d"] = Value::String(encode(&[9; 32]));
		assert!(PublicJwk::from_json(&okp).is_err());
		let mut ec = PublicJwk::ec_p256(&[3; 32], &[4; 32]).unwrap().to_json();
		ec["crv"] = Value::String("P-384".into());
		assert!(PublicJwk::from_json(&ec).is_err());
		assert!(PublicJwk::from_json(&json!({"kty": "oct", "k": "AQAB"})).is_err());
		assert!(PublicJwk::from_json(&json!(["no"])).is_err());
	}

	#[test]
	fn rejects_non_canonical_base64url() {
		let jwk = PublicJwk::okp_ed25519(&[5; 32]).unwrap().to_json();
		let mut padded = jwk.clone();
		padded["x"] = Value::String(format!("{}=", jwk["x"].as_str().unwrap()));
		assert!(PublicJwk::from_json(&padded).is_err());
	}

	// RFC 7638: miembros requeridos en orden lexicográfico, sin espacios
	#[test]
	fn the_thumbprint_input_is_the_canonical_rfc7638_json() {
		let ec = PublicJwk::ec_p256(&[3; 32], &[4; 32]).unwrap();
		assert_eq!(
			ec.thumbprint_input(),
			format!(
				r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
				encode(&[3; 32]),
				encode(&[4; 32])
			)
		);
		let rsa = PublicJwk::rsa(&rsa_modulus(), &[1, 0, 1]).unwrap();
		assert!(
			rsa.thumbprint_input()
				.starts_with(r#"{"e":"AQAB","kty":"RSA","n":""#)
		);
	}
}
