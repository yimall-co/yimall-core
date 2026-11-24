//! Nivel de confianza del cliente (BR-001).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TrustLevel {
	/// Aplicación de Trucker.
	FirstParty,
	/// Aplicación de un integrador externo; todo cliente nace así (BR-001).
	#[default]
	ThirdParty,
}

impl TrustLevel {
	/// Para rehidratar desde almacenamiento.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"first_party" => Ok(Self::FirstParty),
			"third_party" => Ok(Self::ThirdParty),
			other => Err(DomainError::invalid_client_metadata(format!(
				"nivel de confianza desconocido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::FirstParty => "first_party",
			Self::ThirdParty => "third_party",
		}
	}

	pub fn is_first_party(&self) -> bool {
		matches!(self, Self::FirstParty)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-001: todo cliente nace como tercero.
	#[test]
	fn default_is_third_party() {
		assert_eq!(TrustLevel::default(), TrustLevel::ThirdParty);
	}

	#[test]
	fn as_str_round_trips() {
		for level in [TrustLevel::FirstParty, TrustLevel::ThirdParty] {
			assert_eq!(TrustLevel::parse(level.as_str()).unwrap(), level);
		}
		assert!(TrustLevel::parse("other").is_err());
	}

	#[test]
	fn reports_whether_it_is_first_party() {
		assert!(TrustLevel::FirstParty.is_first_party());
		assert!(!TrustLevel::ThirdParty.is_first_party());
	}
}
