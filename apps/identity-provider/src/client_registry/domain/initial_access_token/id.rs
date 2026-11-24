//! Identificador del initial access token.

use std::fmt;

use crate::shared_kernel::DomainError;

const MAX_LEN: usize = 64;

/// Identificador opaco del initial access token (distinto de su valor
/// secreto): es lo que aparece en la auditoría (FR-089) y lo que usa el
/// administrador para revocarlo (FR-090).
///
/// Formato: de 1 a 64 caracteres ASCII entre letras, dígitos, `-` y `_`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InitialAccessTokenId(String);

impl InitialAccessTokenId {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let valid_chars = raw
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
		if raw.is_empty() || raw.len() > MAX_LEN || !valid_chars {
			return Err(DomainError::invalid_client_metadata(format!(
				"el id del initial access token debe tener entre 1 y {MAX_LEN} caracteres \
				 (letras, dígitos, '-' o '_')"
			)));
		}
		Ok(Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for InitialAccessTokenId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	#[test]
	fn accepts_alphanumerics_hyphen_and_underscore() {
		for raw in ["iat-0042", "AbC123", "a_b-c", "x"] {
			assert_eq!(InitialAccessTokenId::parse(raw).unwrap().as_str(), raw);
		}
	}

	#[test]
	fn accepts_up_to_64_characters() {
		assert!(InitialAccessTokenId::parse(&"a".repeat(64)).is_ok());
	}

	#[test]
	fn rejects_empty_too_long_and_foreign_characters() {
		for raw in ["", " ", "a b", "a/b", "ñandú", "a.b"] {
			let error = InitialAccessTokenId::parse(raw).expect_err(raw);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata),
				"{raw}"
			);
		}
		assert!(InitialAccessTokenId::parse(&"a".repeat(65)).is_err());
	}

	// FR-089: el id del token identifica al sujeto afectado en la auditoría
	#[test]
	fn equality_is_by_value_and_display_renders_the_raw_id() {
		let a = InitialAccessTokenId::parse("iat-0042").unwrap();
		assert_eq!(a, InitialAccessTokenId::parse("iat-0042").unwrap());
		assert_ne!(a, InitialAccessTokenId::parse("iat-0043").unwrap());
		assert_eq!(a.to_string(), "iat-0042");
	}
}
