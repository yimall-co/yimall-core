//! Origen del registro (inmutable una vez creado el cliente).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistrationOrigin {
	/// Registro abierto, sin initial access token.
	Open,
	/// Registro con initial access token.
	Token,
}

impl RegistrationOrigin {
	/// Para rehidratar desde almacenamiento.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"open" => Ok(Self::Open),
			"token" => Ok(Self::Token),
			other => Err(DomainError::invalid_client_metadata(format!(
				"origen de registro desconocido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Open => "open",
			Self::Token => "token",
		}
	}

	/// BR-002 / BR-003: solo el registro con token puede usar `client_credentials`.
	pub fn allows_client_credentials(&self) -> bool {
		matches!(self, Self::Token)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn as_str_round_trips() {
		for origin in [RegistrationOrigin::Open, RegistrationOrigin::Token] {
			assert_eq!(RegistrationOrigin::parse(origin.as_str()).unwrap(), origin);
		}
		assert!(RegistrationOrigin::parse("other").is_err());
	}

	// BR-002, BR-003: solo el registro con token puede pedir client_credentials.
	#[test]
	fn only_token_origin_allows_client_credentials() {
		assert!(RegistrationOrigin::Token.allows_client_credentials());
		assert!(!RegistrationOrigin::Open.allows_client_credentials());
	}
}
