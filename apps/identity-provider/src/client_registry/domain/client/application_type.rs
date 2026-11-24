//! `application_type` de OpenID Connect; decide las reglas de redirect URIs.

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ApplicationType {
	/// Valor por defecto (FR-035).
	#[default]
	Web,
	Native,
}

impl ApplicationType {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"web" => Ok(Self::Web),
			"native" => Ok(Self::Native),
			other => Err(DomainError::invalid_client_metadata(format!(
				"application_type no admitido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Web => "web",
			Self::Native => "native",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-035
	#[test]
	fn default_is_web() {
		assert_eq!(ApplicationType::default(), ApplicationType::Web);
	}

	// FR-036
	#[test]
	fn parses_web_and_native_only() {
		assert_eq!(ApplicationType::parse("web").unwrap(), ApplicationType::Web);
		assert_eq!(
			ApplicationType::parse("native").unwrap(),
			ApplicationType::Native
		);
		for bad in ["mobile", "Web", ""] {
			let error = ApplicationType::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn as_str_round_trips() {
		for kind in [ApplicationType::Web, ApplicationType::Native] {
			assert_eq!(ApplicationType::parse(kind.as_str()).unwrap(), kind);
		}
	}
}
