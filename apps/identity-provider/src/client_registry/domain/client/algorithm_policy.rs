//! Política de algoritmos del dominio (D-3, D-4, D-5) y catálogo de
//! algoritmos que aporta `key-management` (FR-030).

use std::collections::{BTreeSet, HashSet};

use super::{OptionalSigningAlg, SigningAlg};

/// Catálogo de algoritmos admitidos por el Identity Provider, ya traducido a
/// tipos propios de `client-registry` (no comparte tipos con `key-management`).
/// Lo entrega el puerto ACL `AlgorithmCatalogPort`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlgorithmCatalog {
	/// Firma de ID token y de `private_key_jwt`.
	pub id_token_and_client_auth_signing_algs: Vec<String>,
	/// Firma de userinfo y de request objects (puede incluir `none`).
	pub userinfo_and_request_object_signing_algs: Vec<String>,
	/// Cifrado `alg`.
	pub encryption_algs: Vec<String>,
	/// Cifrado `enc`.
	pub encryption_encs: Vec<String>,
}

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
	signing_algs: HashSet<SigningAlg>,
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
			signing_algs: HashSet::from([SigningAlg::Rs256, SigningAlg::Es256]),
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

	/// Política derivada del catálogo de `key-management` (FR-030): la fuente
	/// única de los algoritmos admitidos. Un valor del catálogo que este
	/// contexto no entiende se ignora. `enc` por defecto (FR-047):
	/// `A128CBC-HS256` si el catálogo lo admite; si no, el primero.
	pub fn from_catalog(catalog: &AlgorithmCatalog) -> Self {
		let default_enc = if catalog.encryption_encs.iter().any(|e| e == "A128CBC-HS256") {
			"A128CBC-HS256".to_owned()
		} else {
			catalog.encryption_encs.first().cloned().unwrap_or_default()
		};
		Self {
			signing_algs: catalog
				.id_token_and_client_auth_signing_algs
				.iter()
				.filter_map(|alg| SigningAlg::parse(alg).ok())
				.collect(),
			optional_signing_algs: catalog
				.userinfo_and_request_object_signing_algs
				.iter()
				.filter_map(|alg| OptionalSigningAlg::parse(alg).ok())
				.collect(),
			..Self::default_mvp().with_encryption(
				catalog.encryption_algs.iter().cloned(),
				catalog.encryption_encs.iter().cloned(),
			)
		}
		.with_default_enc(default_enc)
	}

	/// Sustituye los algoritmos de firma admitidos del ID token y de
	/// `private_key_jwt`.
	pub fn with_signing_algs(mut self, algs: impl IntoIterator<Item = SigningAlg>) -> Self {
		self.signing_algs = algs.into_iter().collect();
		self
	}

	pub fn allows_signing_alg(&self, alg: SigningAlg) -> bool {
		self.signing_algs.contains(&alg)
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

	fn catalog() -> AlgorithmCatalog {
		let strings = |values: &[&str]| values.iter().map(|v| (*v).to_owned()).collect();
		AlgorithmCatalog {
			id_token_and_client_auth_signing_algs: strings(&["RS256", "ES256", "EdDSA"]),
			userinfo_and_request_object_signing_algs: strings(&["none", "RS256", "ES256", "EdDSA"]),
			encryption_algs: strings(&["RSA-OAEP", "RSA-OAEP-256"]),
			encryption_encs: strings(&["A128CBC-HS256", "A256GCM"]),
		}
	}

	// FR-030: el catálogo de key-management es la fuente de la política
	#[test]
	fn fr030_from_catalog_admits_what_the_catalog_lists() {
		let policy = AlgorithmPolicy::from_catalog(&catalog());
		for alg in [SigningAlg::Rs256, SigningAlg::Es256, SigningAlg::EdDsa] {
			assert!(policy.allows_signing_alg(alg), "{alg:?}");
			assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::Signed(alg)));
		}
		assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::None));
		for alg in ["RSA-OAEP", "RSA-OAEP-256"] {
			assert!(policy.allows_encryption_alg(alg), "{alg}");
		}
		assert!(!policy.allows_encryption_alg("RSA1_5"));
		for enc in ["A128CBC-HS256", "A256GCM"] {
			assert!(policy.allows_encryption_enc(enc), "{enc}");
		}
		assert!(!policy.allows_encryption_enc("A192GCM"));
		assert_eq!(policy.default_enc(), "A128CBC-HS256");
		assert!(!policy.allow_http_post_logout_for_confidential());
	}

	// BR-011: none no es una firma del ID token ni de private_key_jwt
	#[test]
	fn br011_none_is_never_an_id_token_signing_alg() {
		assert!(SigningAlg::parse("none").is_err());
		let policy = AlgorithmPolicy::from_catalog(&catalog());
		assert!(policy.allows_signing_alg(SigningAlg::Rs256));
	}

	// Lo que el catálogo no lista no se admite, y lo que no entiende se ignora
	#[test]
	fn a_narrower_catalog_narrows_the_policy_and_unknown_values_are_ignored() {
		let mut narrow = catalog();
		narrow.id_token_and_client_auth_signing_algs = vec!["ES256".into(), "PS512".into()];
		narrow.userinfo_and_request_object_signing_algs = vec!["none".into()];
		narrow.encryption_encs = vec!["A256GCM".into()];
		let policy = AlgorithmPolicy::from_catalog(&narrow);
		assert!(policy.allows_signing_alg(SigningAlg::Es256));
		assert!(!policy.allows_signing_alg(SigningAlg::Rs256));
		assert!(!policy.allows_optional_signing_alg(OptionalSigningAlg::Signed(SigningAlg::Rs256)));
		assert_eq!(policy.default_enc(), "A256GCM");
	}

	// D-4 (política por defecto): RS256 y ES256 firman el ID token
	#[test]
	fn default_mvp_signs_id_tokens_with_rs256_and_es256_only() {
		let policy = AlgorithmPolicy::default_mvp();
		assert!(policy.allows_signing_alg(SigningAlg::Rs256));
		assert!(policy.allows_signing_alg(SigningAlg::Es256));
		assert!(!policy.allows_signing_alg(SigningAlg::EdDsa));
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
