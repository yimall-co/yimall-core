//! Adaptador en proceso del catálogo de algoritmos (FR-030, US-011).

use crate::client_registry::application::ports::AlgorithmCatalogPort;
use crate::client_registry::domain::AlgorithmCatalog;
use crate::key_management::application::GetAlgorithmCatalog;

/// Llama a la consulta de catálogo de `key-management` y la traduce a los
/// tipos propios de `client-registry`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InProcessAlgorithmCatalog {
	query: GetAlgorithmCatalog,
}

impl InProcessAlgorithmCatalog {
	pub fn new(query: GetAlgorithmCatalog) -> Self {
		Self { query }
	}
}

impl AlgorithmCatalogPort for InProcessAlgorithmCatalog {
	fn catalog(&self) -> AlgorithmCatalog {
		let catalog = self.query.handle();
		AlgorithmCatalog {
			id_token_and_client_auth_signing_algs: catalog.id_token_and_client_auth_signing_algs(),
			userinfo_and_request_object_signing_algs: catalog
				.userinfo_and_request_object_signing_algs(),
			encryption_algs: catalog.encryption_algs(),
			encryption_encs: catalog.encryption_encs(),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::{AlgorithmPolicy, OptionalSigningAlg, SigningAlg};

	fn strings(values: &[&str]) -> Vec<String> {
		values.iter().map(|v| (*v).to_owned()).collect()
	}

	// FR-030 / US-011: el catálogo que ve client-registry es el de key-management
	#[test]
	fn us011_the_adapter_translates_the_key_management_catalog() {
		let catalog = InProcessAlgorithmCatalog::default().catalog();
		assert_eq!(
			catalog.id_token_and_client_auth_signing_algs,
			strings(&["RS256", "ES256", "EdDSA"])
		);
		assert_eq!(
			catalog.userinfo_and_request_object_signing_algs,
			strings(&["none", "RS256", "ES256", "EdDSA"])
		);
		assert_eq!(
			catalog.encryption_algs,
			strings(&["RSA-OAEP", "RSA-OAEP-256"])
		);
		assert_eq!(
			catalog.encryption_encs,
			strings(&["A128CBC-HS256", "A256GCM"])
		);
	}

	// La política derivada admite todo el catálogo (incluido EdDSA y el cifrado)
	#[test]
	fn us011_the_policy_built_from_the_adapter_admits_the_whole_catalog() {
		let policy = AlgorithmPolicy::from_catalog(&InProcessAlgorithmCatalog::default().catalog());
		assert!(policy.allows_signing_alg(SigningAlg::EdDsa));
		assert!(policy.allows_optional_signing_alg(OptionalSigningAlg::None));
		assert!(policy.allows_encryption_alg("RSA-OAEP-256"));
		assert!(policy.allows_encryption_enc("A256GCM"));
	}
}
