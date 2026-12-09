//! Algoritmos de firma admitidos (BR-014, D-4).

use crate::shared_kernel::DomainError;

/// Firma real: RS256, ES256 o EdDSA. Se usa en `id_token_signed_response_alg`
/// y `token_endpoint_auth_signing_alg`. Cuáles se admiten **no** lo decide
/// este tipo sino la `AlgorithmPolicy`, que sale del catálogo de
/// `key-management`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SigningAlg {
	/// Valor por defecto del ID token (FR-041).
	#[default]
	Rs256,
	Es256,
	EdDsa,
}

impl SigningAlg {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"RS256" => Ok(Self::Rs256),
			"ES256" => Ok(Self::Es256),
			"EdDSA" => Ok(Self::EdDsa),
			other => Err(DomainError::invalid_client_metadata(format!(
				"algoritmo de firma no admitido: {other:?} (solo RS256, ES256 o EdDSA)"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Rs256 => "RS256",
			Self::Es256 => "ES256",
			Self::EdDsa => "EdDSA",
		}
	}
}

/// Algoritmo de firma que además admite `none`: aplica a
/// `userinfo_signed_response_alg` y `request_object_signing_alg` (FR-049, D-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionalSigningAlg {
	None,
	Signed(SigningAlg),
}

impl OptionalSigningAlg {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"none" => Ok(Self::None),
			other => SigningAlg::parse(other).map(Self::Signed).map_err(|_| {
				DomainError::invalid_client_metadata(format!(
					"algoritmo no admitido: {other:?} (solo none, RS256, ES256 o EdDSA)"
				))
			}),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::None => "none",
			Self::Signed(alg) => alg.as_str(),
		}
	}

	/// `false` para `none`: no hay firma verificable.
	pub fn is_signed(&self) -> bool {
		matches!(self, Self::Signed(_))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	// FR-028, FR-042, BR-014; catálogo de key-management (FR-030)
	#[test]
	fn signing_alg_knows_rs256_es256_and_eddsa() {
		assert_eq!(SigningAlg::parse("RS256").unwrap(), SigningAlg::Rs256);
		assert_eq!(SigningAlg::parse("ES256").unwrap(), SigningAlg::Es256);
		assert_eq!(SigningAlg::parse("EdDSA").unwrap(), SigningAlg::EdDsa);
		assert_eq!(SigningAlg::EdDsa.as_str(), "EdDSA");
	}

	#[test]
	fn signing_alg_rejects_everything_else_including_none() {
		for bad in ["none", "HS256", "PS256", "RS512", "rs256", "eddsa", ""] {
			let error = SigningAlg::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	// FR-041
	#[test]
	fn signing_alg_default_is_rs256() {
		assert_eq!(SigningAlg::default(), SigningAlg::Rs256);
	}

	// FR-049, D-4
	#[test]
	fn optional_signing_alg_accepts_none_rs256_and_es256() {
		assert_eq!(
			OptionalSigningAlg::parse("none").unwrap(),
			OptionalSigningAlg::None
		);
		assert_eq!(
			OptionalSigningAlg::parse("RS256").unwrap(),
			OptionalSigningAlg::Signed(SigningAlg::Rs256)
		);
		assert_eq!(
			OptionalSigningAlg::parse("ES256").unwrap(),
			OptionalSigningAlg::Signed(SigningAlg::Es256)
		);
	}

	#[test]
	fn optional_signing_alg_rejects_others() {
		for bad in ["HS256", "None", ""] {
			let error = OptionalSigningAlg::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn optional_signing_alg_reports_whether_it_is_a_real_signature() {
		assert!(!OptionalSigningAlg::None.is_signed());
		assert!(OptionalSigningAlg::Signed(SigningAlg::Es256).is_signed());
	}

	#[test]
	fn as_str_round_trips() {
		for alg in [SigningAlg::Rs256, SigningAlg::Es256] {
			assert_eq!(SigningAlg::parse(alg.as_str()).unwrap(), alg);
		}
		for alg in [
			OptionalSigningAlg::None,
			OptionalSigningAlg::Signed(SigningAlg::Rs256),
			OptionalSigningAlg::Signed(SigningAlg::Es256),
		] {
			assert_eq!(OptionalSigningAlg::parse(alg.as_str()).unwrap(), alg);
		}
	}
}
