//! Identificador del administrador autenticado.

use super::InvalidValue;

const MAX_LEN: usize = 128;

/// Quién opera la API de administración. Lo aporta quien autentica; aquí solo
/// se exige un texto no vacío y razonable.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AdministratorId(String);

impl AdministratorId {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid =
			!raw.trim().is_empty() && raw.len() <= MAX_LEN && !raw.chars().any(char::is_control);
		if valid {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("administrator_id"))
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
	fn accepts_reasonable_text_and_rejects_empty_long_or_control() {
		assert!(AdministratorId::parse("admin-1").is_ok());
		for bad in ["", "   ", "a\nb", &"x".repeat(129)] {
			assert!(AdministratorId::parse(bad).is_err(), "{bad:?}");
		}
	}
}
