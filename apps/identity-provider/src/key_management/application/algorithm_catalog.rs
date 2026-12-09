//! Catálogo de algoritmos admitidos (US-011, FR-030, BR-001, BR-002, BR-011).
//!
//! Fuente única: la consumen `client-registry` (por su puerto ACL) y el
//! documento de descubrimiento (FR-028), así que ambos coinciden.

use crate::key_management::domain::{Algorithm, ContentEncryption};

/// El valor que se admite solo para userinfo y request objects (BR-011).
pub const NONE_ALG: &str = "none";

/// Algoritmos que admite el Identity Provider. Son valores estáticos del
/// MVP (BR-001, BR-002); la consulta no toca el almacenamiento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlgorithmCatalog {
	signing: Vec<Algorithm>,
	encryption_algs: Vec<Algorithm>,
	encryption_encs: Vec<ContentEncryption>,
}

impl AlgorithmCatalog {
	/// El catálogo del MVP.
	pub fn mvp() -> Self {
		Self {
			signing: Algorithm::SIGNING.to_vec(),
			encryption_algs: Algorithm::ENCRYPTION.to_vec(),
			encryption_encs: ContentEncryption::ALL.to_vec(),
		}
	}

	/// Firma del ID token y de `private_key_jwt`: RS256, ES256 y EdDSA. Nunca
	/// `none` (BR-011).
	pub fn id_token_and_client_auth_signing_algs(&self) -> Vec<String> {
		names(&self.signing)
	}

	/// Firma de userinfo y de request objects: `none` más las firmas
	/// (BR-011).
	pub fn userinfo_and_request_object_signing_algs(&self) -> Vec<String> {
		std::iter::once(NONE_ALG.to_owned())
			.chain(names(&self.signing))
			.collect()
	}

	/// Cifrado `alg`: RSA-OAEP y RSA-OAEP-256.
	pub fn encryption_algs(&self) -> Vec<String> {
		names(&self.encryption_algs)
	}

	/// Cifrado `enc`: A128CBC-HS256 y A256GCM.
	pub fn encryption_encs(&self) -> Vec<String> {
		self.encryption_encs
			.iter()
			.map(|enc| enc.as_str().to_owned())
			.collect()
	}
}

fn names(algorithms: &[Algorithm]) -> Vec<String> {
	algorithms
		.iter()
		.map(|alg| alg.as_str().to_owned())
		.collect()
}

/// Caso de uso de consulta del catálogo.
#[derive(Debug, Clone, Copy, Default)]
pub struct GetAlgorithmCatalog;

impl GetAlgorithmCatalog {
	pub fn new() -> Self {
		Self
	}

	pub fn handle(&self) -> AlgorithmCatalog {
		AlgorithmCatalog::mvp()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn strings(values: &[&str]) -> Vec<String> {
		values.iter().map(|v| (*v).to_owned()).collect()
	}

	// FR-030, BR-001: firma de ID token y de private_key_jwt
	#[test]
	fn fr030_id_token_and_private_key_jwt_admit_rs256_es256_eddsa() {
		let catalog = GetAlgorithmCatalog::new().handle();
		assert_eq!(
			catalog.id_token_and_client_auth_signing_algs(),
			strings(&["RS256", "ES256", "EdDSA"])
		);
	}

	// FR-030, BR-011: none solo en userinfo y request objects
	#[test]
	fn fr030_userinfo_and_request_objects_also_admit_none() {
		let catalog = AlgorithmCatalog::mvp();
		assert_eq!(
			catalog.userinfo_and_request_object_signing_algs(),
			strings(&["none", "RS256", "ES256", "EdDSA"])
		);
		assert!(
			!catalog
				.id_token_and_client_auth_signing_algs()
				.contains(&NONE_ALG.to_owned())
		);
	}

	// FR-030, BR-002
	#[test]
	fn fr030_encryption_admits_rsa_oaep_pair_and_the_two_encs() {
		let catalog = AlgorithmCatalog::mvp();
		assert_eq!(
			catalog.encryption_algs(),
			strings(&["RSA-OAEP", "RSA-OAEP-256"])
		);
		assert_eq!(
			catalog.encryption_encs(),
			strings(&["A128CBC-HS256", "A256GCM"])
		);
	}
}
