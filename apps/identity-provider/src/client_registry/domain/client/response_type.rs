//! Response types admitidos (BR-012): en el MVP solo `code`.

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResponseType {
	Code,
}

impl ResponseType {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"code" => Ok(Self::Code),
			other => Err(DomainError::invalid_client_metadata(format!(
				"response_type no admitido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Code => "code",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-018, BR-012
	#[test]
	fn only_code_is_supported() {
		assert_eq!(ResponseType::parse("code").unwrap(), ResponseType::Code);
		assert_eq!(ResponseType::Code.as_str(), "code");
		for bad in ["token", "id_token", "code token", "Code", ""] {
			let error = ResponseType::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}
}
