//! `subject_type`: en el MVP solo `public` (BR-013).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SubjectType {
	#[default]
	Public,
}

impl SubjectType {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"public" => Ok(Self::Public),
			other => Err(DomainError::invalid_client_metadata(format!(
				"subject_type no admitido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Public => "public",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-043
	#[test]
	fn default_is_public() {
		assert_eq!(SubjectType::default(), SubjectType::Public);
	}

	// FR-044, BR-013
	#[test]
	fn only_public_is_accepted() {
		assert_eq!(SubjectType::parse("public").unwrap(), SubjectType::Public);
		assert_eq!(SubjectType::Public.as_str(), "public");
		for bad in ["pairwise", "Public", ""] {
			let error = SubjectType::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}
}
