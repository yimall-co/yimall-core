//! Identificador opaco de un bloqueo de IP.

use super::InvalidValue;

/// Id opaco y único del bloqueo (UUID en texto minúsculo, 8-4-4-4-12). Lo
/// genera la capa de aplicación; aquí solo se valida la forma.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IpBlockId(String);

impl IpBlockId {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let well_formed = raw.len() == 36
			&& raw.char_indices().all(|(index, c)| match index {
				8 | 13 | 18 | 23 => c == '-',
				_ => c.is_ascii_digit() || matches!(c, 'a'..='f'),
			});
		if well_formed {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("ip_block_id"))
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
	fn accepts_a_lowercase_uuid_and_rejects_anything_else() {
		let raw = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
		assert_eq!(IpBlockId::parse(raw).unwrap().as_str(), raw);
		for bad in ["", "bloqueo-1", "7F3C2A10-1B2C-4D3E-8F4A-5B6C7D8E9F00"] {
			assert!(IpBlockId::parse(bad).is_err(), "{bad}");
		}
	}
}
