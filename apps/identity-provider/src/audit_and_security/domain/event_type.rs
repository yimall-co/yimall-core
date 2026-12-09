//! Tipo de un evento de seguridad, tal como lo publica el origen.

use super::InvalidValue;

const MAX_LEN: usize = 100;

/// Nombre del tipo de evento, literal del origen (decisión 5): letras, dígitos
/// y `_ - . :`, de 1 a 100 caracteres. No se traduce ni se mapea.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EventType(String);

impl EventType {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid = !raw.is_empty()
			&& raw.len() <= MAX_LEN
			&& raw
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'));
		if valid {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("event_type"))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn accepts_literal_origin_names() {
		for ok in ["key_revoked", "rotation_failed", "a", "x.y-z:1"] {
			assert_eq!(EventType::parse(ok).unwrap().as_str(), ok);
		}
	}

	#[test]
	fn rejects_empty_long_or_unusual_characters() {
		for bad in ["", "con espacio", "tilde\u{e9}", "a/b", &"x".repeat(101)] {
			assert!(EventType::parse(bad).is_err(), "{bad:?}");
		}
	}
}
