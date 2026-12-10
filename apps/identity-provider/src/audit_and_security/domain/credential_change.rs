//! Tipo de credencial y tipo de cambio de las señales de credencial
//! (BR-022, FR-078, FR-079).

/// `credential_type` del SET: contraseña o factor TOTP (BR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialType {
	Password,
	Totp,
}

impl CredentialType {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Password => "password",
			Self::Totp => "totp",
		}
	}
}

/// `change_type` de `credential-change`: `update` para la contraseña,
/// `create` o `delete` para un factor (FR-078).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeType {
	Create,
	Update,
	Delete,
}

impl ChangeType {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Create => "create",
			Self::Update => "update",
			Self::Delete => "delete",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-022: valores literales del SET
	#[test]
	fn the_literals_are_the_ones_of_the_spec() {
		assert_eq!(CredentialType::Password.as_str(), "password");
		assert_eq!(CredentialType::Totp.as_str(), "totp");
		assert_eq!(ChangeType::Create.as_str(), "create");
		assert_eq!(ChangeType::Update.as_str(), "update");
		assert_eq!(ChangeType::Delete.as_str(), "delete");
	}
}
