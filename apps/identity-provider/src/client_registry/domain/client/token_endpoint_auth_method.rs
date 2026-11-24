//! Métodos de autenticación del cliente en el endpoint de token (BR-015).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TokenEndpointAuthMethod {
	None,
	/// Valor por defecto de la RFC 7591 (FR-023).
	#[default]
	ClientSecretBasic,
	ClientSecretPost,
	PrivateKeyJwt,
}

impl TokenEndpointAuthMethod {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"none" => Ok(Self::None),
			"client_secret_basic" => Ok(Self::ClientSecretBasic),
			"client_secret_post" => Ok(Self::ClientSecretPost),
			"private_key_jwt" => Ok(Self::PrivateKeyJwt),
			other => Err(DomainError::invalid_client_metadata(format!(
				"token_endpoint_auth_method no admitido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::None => "none",
			Self::ClientSecretBasic => "client_secret_basic",
			Self::ClientSecretPost => "client_secret_post",
			Self::PrivateKeyJwt => "private_key_jwt",
		}
	}

	/// Solo `client_secret_basic` y `client_secret_post` tienen `client_secret`.
	pub fn uses_secret(&self) -> bool {
		matches!(self, Self::ClientSecretBasic | Self::ClientSecretPost)
	}

	/// Un cliente confidencial puede guardar una credencial; el público
	/// se registra con `none`.
	pub fn is_confidential(&self) -> bool {
		!matches!(self, Self::None)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-024, BR-015
	#[test]
	fn parses_the_four_supported_methods() {
		assert_eq!(
			TokenEndpointAuthMethod::parse("none").unwrap(),
			TokenEndpointAuthMethod::None
		);
		assert_eq!(
			TokenEndpointAuthMethod::parse("client_secret_basic").unwrap(),
			TokenEndpointAuthMethod::ClientSecretBasic
		);
		assert_eq!(
			TokenEndpointAuthMethod::parse("client_secret_post").unwrap(),
			TokenEndpointAuthMethod::ClientSecretPost
		);
		assert_eq!(
			TokenEndpointAuthMethod::parse("private_key_jwt").unwrap(),
			TokenEndpointAuthMethod::PrivateKeyJwt
		);
	}

	#[test]
	fn rejects_unknown_methods() {
		for bad in ["client_secret_jwt", "tls_client_auth", "None", ""] {
			let error = TokenEndpointAuthMethod::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	// FR-023
	#[test]
	fn default_is_client_secret_basic() {
		assert_eq!(
			TokenEndpointAuthMethod::default(),
			TokenEndpointAuthMethod::ClientSecretBasic
		);
	}

	// FR-003, FR-004: solo estos dos métodos tienen secreto.
	#[test]
	fn only_basic_and_post_use_a_secret() {
		assert!(TokenEndpointAuthMethod::ClientSecretBasic.uses_secret());
		assert!(TokenEndpointAuthMethod::ClientSecretPost.uses_secret());
		assert!(!TokenEndpointAuthMethod::None.uses_secret());
		assert!(!TokenEndpointAuthMethod::PrivateKeyJwt.uses_secret());
	}

	// FR-022: `none` identifica al cliente público.
	#[test]
	fn none_is_public_and_the_rest_are_confidential() {
		assert!(!TokenEndpointAuthMethod::None.is_confidential());
		assert!(TokenEndpointAuthMethod::ClientSecretBasic.is_confidential());
		assert!(TokenEndpointAuthMethod::ClientSecretPost.is_confidential());
		assert!(TokenEndpointAuthMethod::PrivateKeyJwt.is_confidential());
	}

	#[test]
	fn as_str_round_trips() {
		for method in [
			TokenEndpointAuthMethod::None,
			TokenEndpointAuthMethod::ClientSecretBasic,
			TokenEndpointAuthMethod::ClientSecretPost,
			TokenEndpointAuthMethod::PrivateKeyJwt,
		] {
			assert_eq!(
				TokenEndpointAuthMethod::parse(method.as_str()).unwrap(),
				method
			);
		}
	}
}
