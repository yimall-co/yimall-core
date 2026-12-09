//! `kid` de una clave de firma, sujeto de las alertas «fallos operativos».

use super::InvalidValue;

const MAX_LEN: usize = 128;

/// Identificador de la clave del evento de `key-management`: texto de 1 a
/// 128 caracteres visibles, sin espacios ni caracteres de control. Es propio
/// de este contexto (no importa el de `key-management`, ADR-002).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Kid(String);

impl Kid {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid = !raw.is_empty()
			&& raw.len() <= MAX_LEN
			&& raw.chars().all(|c| !c.is_whitespace() && !c.is_control());
		if valid {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("kid"))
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
	fn accepts_visible_text() {
		assert_eq!(Kid::parse("k-2026-12").unwrap().as_str(), "k-2026-12");
	}

	#[test]
	fn rejects_empty_blank_inner_space_control_and_long() {
		for bad in ["", " ", "a b", "a\tb", "a\u{0}b", &"x".repeat(129)] {
			assert!(Kid::parse(bad).is_err(), "{bad:?}");
		}
	}
}
