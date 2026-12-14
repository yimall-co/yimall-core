//! Nombre y apellidos (BR-002, sección 12): de 1 a 100 caracteres Unicode.

use super::error::FieldRule;

/// Máximo de caracteres Unicode (puntos de código) de un nombre.
pub const MAX_NAME_CHARS: usize = 100;

/// Nombre o apellidos, sin espacios en los extremos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonName(String);

impl PersonName {
	pub fn parse(raw: &str) -> Result<Self, FieldRule> {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			return Err(FieldRule::Required);
		}
		if trimmed.chars().count() > MAX_NAME_CHARS {
			return Err(FieldRule::TooLong);
		}
		if trimmed.chars().any(char::is_control) {
			return Err(FieldRule::InvalidFormat);
		}
		Ok(Self(trimmed.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// US-004: nombre vacío y apellidos de 101 caracteres se rechazan
	#[test]
	fn empty_and_overlong_names_are_rejected() {
		assert_eq!(PersonName::parse(""), Err(FieldRule::Required));
		assert_eq!(PersonName::parse("  \t"), Err(FieldRule::Required));
		assert_eq!(PersonName::parse(&"a".repeat(101)), Err(FieldRule::TooLong));
		assert!(PersonName::parse(&"a".repeat(100)).is_ok());
	}

	// Se cuentan caracteres Unicode, no bytes
	#[test]
	fn the_limit_counts_unicode_characters_not_bytes() {
		assert!(PersonName::parse(&"ñ".repeat(100)).is_ok());
		assert_eq!(PersonName::parse(&"ñ".repeat(101)), Err(FieldRule::TooLong));
	}

	#[test]
	fn surrounding_whitespace_is_removed_and_controls_rejected() {
		assert_eq!(
			PersonName::parse("  Ana María ").unwrap().as_str(),
			"Ana María"
		);
		assert_eq!(PersonName::parse("Ana\u{0}"), Err(FieldRule::InvalidFormat));
	}
}
