//! Token de navegador del autorregistro (decisión 10 del ODD, FR-005).
//!
//! El navegador que hace el alta recibe una cookie con un token aleatorio de
//! 256 bits; la base solo guarda su hash SHA-256. Como el token ya tiene
//! entropía de sobra, un hash rápido sin sal es suficiente.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use thiserror::Error;

use super::secret::SecretText;
use crate::shared_kernel::constant_time_eq;

const TOKEN_BYTES: usize = 32;
/// Longitud del token en base64url sin relleno.
const TOKEN_CHARS: usize = 43;

/// Token en claro: solo vive en la cookie y en memoria. `Debug` redactado.
#[derive(Clone)]
pub struct BrowserToken(SecretText);

impl BrowserToken {
	pub fn generate() -> Result<Self, getrandom::Error> {
		let mut bytes = [0_u8; TOKEN_BYTES];
		getrandom::fill(&mut bytes)?;
		Ok(Self(SecretText::new(URL_SAFE_NO_PAD.encode(bytes))))
	}

	/// Interpreta el valor de una cookie. `None` si no tiene la forma de un
	/// token generado por este servicio (no se distingue el motivo).
	pub fn parse(raw: &str) -> Option<Self> {
		let well_formed = raw.len() == TOKEN_CHARS
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
		well_formed.then(|| Self(SecretText::new(raw)))
	}

	/// Valor para la cookie; quien lo llama no debe registrarlo.
	pub fn expose(&self) -> &str {
		self.0.expose()
	}

	pub fn hash(&self) -> TokenHash {
		let digest = Sha256::digest(self.0.expose().as_bytes());
		let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
		TokenHash(hex)
	}
}

impl fmt::Debug for BrowserToken {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("BrowserToken(<redacted>)")
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el hash del token no es un SHA-256 en hexadecimal")]
pub struct InvalidTokenHash;

/// Hash del token (64 caracteres hexadecimales en minúscula).
#[derive(Clone, PartialEq, Eq)]
pub struct TokenHash(String);

impl TokenHash {
	pub fn restore(raw: &str) -> Result<Self, InvalidTokenHash> {
		let valid = raw.len() == 64
			&& raw
				.bytes()
				.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
		valid.then(|| Self(raw.to_owned())).ok_or(InvalidTokenHash)
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}

	/// Comparación en tiempo constante.
	pub fn matches(&self, other: &Self) -> bool {
		constant_time_eq(self.0.as_bytes(), other.0.as_bytes())
	}
}

impl fmt::Debug for TokenHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("TokenHash(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_generated_token_has_256_bits_and_is_never_repeated() {
		let first = BrowserToken::generate().unwrap();
		let second = BrowserToken::generate().unwrap();
		assert_eq!(first.expose().len(), TOKEN_CHARS);
		assert_eq!(URL_SAFE_NO_PAD.decode(first.expose()).unwrap().len(), 32);
		assert_ne!(first.expose(), second.expose());
	}

	#[test]
	fn parse_accepts_only_the_generated_shape() {
		let token = BrowserToken::generate().unwrap();
		assert!(BrowserToken::parse(token.expose()).is_some());
		for bad in ["", "abc", &"a".repeat(44), &"a".repeat(42), &"+".repeat(43)] {
			assert!(BrowserToken::parse(bad).is_none(), "{bad:?}");
		}
	}

	#[test]
	fn the_hash_is_stable_distinct_and_restorable() {
		let token = BrowserToken::generate().unwrap();
		let other = BrowserToken::generate().unwrap();
		assert_eq!(token.hash(), token.hash());
		assert!(token.hash().matches(&token.hash()));
		assert!(!token.hash().matches(&other.hash()));
		assert_eq!(
			TokenHash::restore(token.hash().as_str()).unwrap(),
			token.hash()
		);
		assert_ne!(token.hash().as_str(), token.expose());
	}

	#[test]
	fn restore_rejects_anything_but_lowercase_sha256_hex() {
		for bad in ["", "zz", &"A".repeat(64), &"a".repeat(63), &"g".repeat(64)] {
			assert_eq!(TokenHash::restore(bad), Err(InvalidTokenHash), "{bad:?}");
		}
	}

	#[test]
	fn debug_never_reveals_the_token_or_its_hash() {
		let token = BrowserToken::generate().unwrap();
		assert!(!format!("{token:?}").contains(token.expose()));
		assert!(!format!("{:?}", token.hash()).contains(token.hash().as_str()));
	}
}
