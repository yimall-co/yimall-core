//! `sub`: identificador del usuario final.

use super::InvalidValue;

/// `sub` del usuario final: UUID en texto minúsculo (8-4-4-4-12), igual para
/// todos los clientes (glosario de la SPEC). Seudónimo: no debe aparecer en
/// logs de error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Subject(String);

impl Subject {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let well_formed = raw.len() == 36
			&& raw.char_indices().all(|(index, c)| match index {
				8 | 13 | 18 | 23 => c == '-',
				_ => c.is_ascii_digit() || matches!(c, 'a'..='f'),
			});
		if well_formed {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("sub"))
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
	fn accepts_a_lowercase_uuid() {
		let raw = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
		assert_eq!(Subject::parse(raw).unwrap().as_str(), raw);
	}

	#[test]
	fn rejects_anything_else() {
		for bad in [
			"",
			"7f3c…",
			"7F3C2A10-1B2C-4D3E-8F4A-5B6C7D8E9F00",
			"7f3c2a1010b2c04d3e08f4a05b6c7d8e9f00",
			"7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f0g",
		] {
			assert!(Subject::parse(bad).is_err(), "{bad}");
		}
	}
}
