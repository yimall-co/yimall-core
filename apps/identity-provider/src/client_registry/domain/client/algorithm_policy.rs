//! Política de algoritmos del dominio (D-3, D-4, D-5).

use std::collections::{BTreeSet, HashSet};

use super::{OptionalSigningAlg, SigningAlg};

/// Configuración inyectada en el dominio con los algoritmos admitidos para
/// los metadatos OIDC de cifrado y de firma opcional.
///
/// - Cifrado (OQ-003, D-3): conjuntos de `alg` y `enc` **vacíos por defecto**,
///   así que cualquier solicitud de cifrado se rechaza hasta configurarlos.
/// - Firma de userinfo y request objects (OQ-004, D-4): `none`, `RS256`,
///   `ES256`.
/// - `http` en `post_logout_redirect_uris` de clientes confidenciales
///   (OQ-030, D-5): rechazado por defecto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlgorithmPolicy {
	encryption_algs: BTreeSet<String>,
	encryption_encs: BTreeSet<String>,
	default_enc: String,
	optional_signing_algs: HashSet<OptionalSigningAlg>,
	allow_http_post_logout_for_confidential: bool,
}

impl AlgorithmPolicy {
	/// Política del MVP (valores por defecto de D-3, D-4 y D-5).
	pub fn default_mvp() -> Self {
		Self {
			encryption_algs: BTreeSet::new(),
			encryption_encs: BTreeSet::new(),
			default_enc: "A128CBC-HS256".to_owned(),
			optional_signing_algs: HashSet::from([
				OptionalSigningAlg::None,
				OptionalSigningAlg::Signed(SigningAlg::Rs256),
				OptionalSigningAlg::Signed(SigningAlg::Es256),
			]),
			allow_http_post_logout_for_confidential: false,
		}
	}

	/// Sustituye los conjuntos admitidos de `alg` y `enc` de cifrado.
	pub fn with_encryption<A, E>(
		mut self,
		algs: impl IntoIterator<Item = A>,
		encs: impl IntoIterator<Item = E>,
	) -> Self
	where
		A: Into<String>,
		E: Into<String>,
	{
		self.encryption_algs = algs.into_iter().map(Into::into).collect();
		self.encryption_encs = encs.into_iter().map(Into::into).collect();
		self
	}

	/// `enc` que se asigna cuando falta (FR-047).
	pub fn with_default_enc(mut self, enc: impl Into<String>) -> Self {
		self.default_enc = enc.into();
		self
	}

	pub fn with_optional_signing_algs(
		mut self,
		algs: impl IntoIterator<Item = OptionalSigningAlg>,
	) -> Self {
		self.optional_signing_algs = algs.into_iter().collect();
		self
	}

	pub fn with_allow_http_post_logout_for_confidential(mut self, allow: bool) -> Self {
		self.allow_http_post_logout_for_confidential = allow;
		self
	}

	pub fn allows_encryption_alg(&self, alg: &str) -> bool {
		self.encryption_algs.contains(alg)
	}

	pub fn allows_encryption_enc(&self, enc: &str) -> bool {
		self.encryption_encs.contains(enc)
	}

	pub fn default_enc(&self) -> &str {
		&self.default_enc
	}

	pub fn allows_optional_signing_alg(&self, alg: OptionalSigningAlg) -> bool {
		self.optional_signing_algs.contains(&alg)
	}

	pub fn allow_http_post_logout_for_confidential(&self) -> bool {
		self.allow_http_post_logout_for_confidential
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// D-3: conjuntos de cifrado vacíos por defecto
	#[test]
	fn default_mvp_admits_no_encryption() {
		let policy = AlgorithmPolicy::default_mvp();
		assert!(!policy.allows_encryption_alg("RSA-OAEP"));
		assert!(!policy.allows_encryption_enc("A128CBC-HS256"));
	}

	// D-3: enc por defecto
	#[test]
	fn default_mvp_uses_a128cbc_hs256_as_default_enc() {
		assert_eq!(
			AlgorithmPolicy::default_mvp().default_enc(),
			"A128CBC-HS256"
		);
	}

	// D-4: firma de userinfo / request object
	#[test]
	fn default_mvp_admits_none_rs256_and_es256_for_userinfo_and_request_objects() {
		let policy = AlgorithmPolicy::default_mvp();
		assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::None));
		assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::Signed(SigningAlg::Rs256)));
		assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::Signed(SigningAlg::Es256)));
	}

	// D-5: http en post_logout_redirect_uris de confidenciales
	#[test]
	fn default_mvp_rejects_http_post_logout_for_confidential_clients() {
		assert!(!AlgorithmPolicy::default_mvp().allow_http_post_logout_for_confidential());
	}

	#[test]
	fn builders_replace_each_setting_without_mutating_the_original() {
		let base = AlgorithmPolicy::default_mvp();
		let tuned = base
			.clone()
			.with_encryption(["RSA-OAEP"], ["A128CBC-HS256", "A256GCM"])
			.with_default_enc("A256GCM")
			.with_optional_signing_algs([OptionalSigningAlg::None])
			.with_allow_http_post_logout_for_confidential(true);
		assert!(tuned.allows_encryption_alg("RSA-OAEP"));
		assert!(!tuned.allows_encryption_alg("RSA1_5"));
		assert!(tuned.allows_encryption_enc("A256GCM"));
		assert_eq!(tuned.default_enc(), "A256GCM");
		assert!(tuned.allows_optional_signing_alg(OptionalSigningAlg::None));
		assert!(!tuned.allows_optional_signing_alg(OptionalSigningAlg::Signed(SigningAlg::Rs256)));
		assert!(tuned.allow_http_post_logout_for_confidential());
		assert!(!base.allows_encryption_alg("RSA-OAEP"));
	}
}
