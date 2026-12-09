//! Identificador de clave (`kid`): huella RFC 7638 del JWK público.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use super::PublicJwk;
use crate::shared_kernel::DomainError;

/// Longitud de un SHA-256 en base64url sin relleno.
const KID_LEN: usize = 43;

/// `kid` de una clave: SHA-256 del JWK público canónico (RFC 7638) en
/// base64url sin relleno. Como solo depende de la parte pública, dos claves
/// distintas nunca comparten `kid` (FR-005) y el valor no se puede
/// escoger. No es secreto.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kid(String);

impl Kid {
	/// Calcula la huella del JWK público.
	pub fn from_public_jwk(jwk: &PublicJwk) -> Self {
		let digest = Sha256::digest(jwk.thumbprint_input().as_bytes());
		Self(URL_SAFE_NO_PAD.encode(digest))
	}

	/// Interpreta un `kid` ya calculado (p. ej. el de una cabecera JWS).
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let well_formed = raw.len() == KID_LEN
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
		if well_formed {
			Ok(Self(raw.to_owned()))
		} else {
			Err(DomainError::invalid_key("`kid` con formato inválido"))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for Kid {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// RFC 7638, sección 3.1: la huella del JWK RSA de ejemplo de la RFC. El
	// módulo del ejemplo es de 2048 bits, así que es un JWK válido aquí.
	#[test]
	fn matches_the_rfc7638_example_thumbprint() {
		let n = "0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw";
		let jwk = PublicJwk::rsa(
			&URL_SAFE_NO_PAD.decode(n).unwrap(),
			&URL_SAFE_NO_PAD.decode("AQAB").unwrap(),
		)
		.unwrap();
		assert_eq!(
			Kid::from_public_jwk(&jwk).as_str(),
			"NzbLsXh8uDCcd-6MNwXF4W_7noWXFZAfHkxZsRGC9Xs"
		);
	}

	// FR-005: el `kid` depende solo de la clave pública
	#[test]
	fn different_keys_get_different_kids_and_equal_keys_the_same() {
		let a = PublicJwk::okp_ed25519(&[1; 32]).unwrap();
		let b = PublicJwk::okp_ed25519(&[2; 32]).unwrap();
		assert_ne!(Kid::from_public_jwk(&a), Kid::from_public_jwk(&b));
		assert_eq!(Kid::from_public_jwk(&a), Kid::from_public_jwk(&a.clone()));
	}

	#[test]
	fn a_computed_kid_parses_back_and_malformed_ones_are_rejected() {
		let jwk = PublicJwk::okp_ed25519(&[1; 32]).unwrap();
		let kid = Kid::from_public_jwk(&jwk);
		assert_eq!(kid.as_str().len(), 43);
		assert_eq!(Kid::parse(kid.as_str()).unwrap(), kid);
		for bad in [
			"",
			"corto",
			&"a".repeat(44),
			&format!("{}=", "a".repeat(42)),
			&"+".repeat(43),
		] {
			assert!(Kid::parse(bad).is_err(), "{bad:?}");
		}
	}
}
