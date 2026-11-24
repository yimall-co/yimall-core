//! Grant types admitidos (BR-012).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantType {
	AuthorizationCode,
	RefreshToken,
	ClientCredentials,
}

impl GrantType {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"authorization_code" => Ok(Self::AuthorizationCode),
			"refresh_token" => Ok(Self::RefreshToken),
			"client_credentials" => Ok(Self::ClientCredentials),
			other => Err(DomainError::invalid_client_metadata(format!(
				"grant_type no admitido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::AuthorizationCode => "authorization_code",
			Self::RefreshToken => "refresh_token",
			Self::ClientCredentials => "client_credentials",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-017, BR-012
	#[test]
	fn parses_the_three_supported_values() {
		assert_eq!(
			GrantType::parse("authorization_code").unwrap(),
			GrantType::AuthorizationCode
		);
		assert_eq!(
			GrantType::parse("refresh_token").unwrap(),
			GrantType::RefreshToken
		);
		assert_eq!(
			GrantType::parse("client_credentials").unwrap(),
			GrantType::ClientCredentials
		);
	}

	#[test]
	fn rejects_other_values_including_implicit_and_wrong_case() {
		for bad in [
			"implicit",
			"password",
			"Authorization_Code",
			"",
			" refresh_token",
		] {
			let error = GrantType::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn as_str_round_trips() {
		for grant in [
			GrantType::AuthorizationCode,
			GrantType::RefreshToken,
			GrantType::ClientCredentials,
		] {
			assert_eq!(GrantType::parse(grant.as_str()).unwrap(), grant);
		}
	}
}
