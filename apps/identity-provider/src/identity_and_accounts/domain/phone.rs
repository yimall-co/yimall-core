//! Teléfono de contacto (BR-016): formato E.164, sin verificar, repetible,
//! no sirve para iniciar sesión y no se entrega a los clientes.

use super::error::FieldRule;

/// Máximo de dígitos de E.164.
const MAX_DIGITS: usize = 15;

/// Teléfono en E.164: `+`, un código de país que no empieza por 0 y hasta 15
/// dígitos en total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone(String);

impl Phone {
	pub fn parse(raw: &str) -> Result<Self, FieldRule> {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			return Err(FieldRule::Required);
		}
		let digits = trimmed.strip_prefix('+').ok_or(FieldRule::InvalidFormat)?;
		let valid = (2..=MAX_DIGITS).contains(&digits.len())
			&& digits.bytes().all(|b| b.is_ascii_digit())
			&& !digits.starts_with('0');
		if !valid {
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

	// US-004: «3001234567» (sin +) se rechaza; «+573001234567» se acepta
	#[test]
	fn only_e164_numbers_are_accepted() {
		assert_eq!(Phone::parse("3001234567"), Err(FieldRule::InvalidFormat));
		assert_eq!(
			Phone::parse("+573001234567").unwrap().as_str(),
			"+573001234567"
		);
	}

	#[test]
	fn malformed_e164_numbers_are_rejected() {
		for bad in [
			"+",
			"+0573001234567",
			"+57 300 123 4567",
			"+57-3001234567",
			"+5730012345678901",
			"+57abc",
			"+5",
		] {
			assert_eq!(Phone::parse(bad), Err(FieldRule::InvalidFormat), "{bad}");
		}
		assert!(Phone::parse("+123456789012345").is_ok());
	}
}
