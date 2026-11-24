//! Hasher de secretos con SHA-256.

use sha2::{Digest, Sha256};

use crate::client_registry::application::ports::SecretHasher;
use crate::client_registry::domain::{ClientSecretHash, TokenHash};
use crate::shared_kernel::DomainError;

/// Hashea con SHA-256 (sin sal).
///
/// Es adecuado porque todos los valores que se hashean los genera el propio
/// registro con 256 bits de entropía (`OsSecretGenerator`): no son
/// contraseñas elegidas por una persona, así que no hace falta un KDF lento
/// ni una sal para resistir ataques de diccionario. La búsqueda de un token
/// por su hash (`find_by_hash`) exige que el hash sea determinista.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sha256SecretHasher;

impl Sha256SecretHasher {
	fn digest(value: &str) -> Vec<u8> {
		Sha256::digest(value.as_bytes()).as_slice().to_vec()
	}
}

impl SecretHasher for Sha256SecretHasher {
	fn hash_client_secret(&self, secret: &str) -> Result<ClientSecretHash, DomainError> {
		ClientSecretHash::from_bytes(Self::digest(secret))
	}

	fn hash_token(&self, token: &str) -> Result<TokenHash, DomainError> {
		TokenHash::from_bytes(Self::digest(token))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// SHA-256("abc"), vector de prueba del NIST (FIPS 180-4).
	const SHA256_ABC: [u8; 32] = [
		0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
		0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
		0x15, 0xad,
	];

	// NFR-002: el secreto se guarda solo como hash SHA-256
	#[test]
	fn nfr002_client_secrets_are_hashed_with_sha256() {
		let hash = Sha256SecretHasher.hash_client_secret("abc").unwrap();
		assert_eq!(hash.as_bytes(), SHA256_ABC);
	}

	// NFR-009: los tokens se guardan solo como hash SHA-256
	#[test]
	fn nfr009_tokens_are_hashed_with_sha256() {
		let hash = Sha256SecretHasher.hash_token("abc").unwrap();
		assert_eq!(hash.as_bytes(), SHA256_ABC);
	}

	#[test]
	fn hashing_is_deterministic_and_input_sensitive() {
		let hasher = Sha256SecretHasher;
		assert!(
			hasher
				.hash_token("valor-1")
				.unwrap()
				.matches(&hasher.hash_token("valor-1").unwrap())
		);
		assert!(
			!hasher
				.hash_token("valor-1")
				.unwrap()
				.matches(&hasher.hash_token("valor-2").unwrap())
		);
	}

	// NFR-002 / NFR-009: el hash no contiene el valor en claro
	#[test]
	fn the_hash_does_not_contain_the_plaintext() {
		let plain = "s3cr3t-en-claro-de-prueba";
		let hash = Sha256SecretHasher.hash_client_secret(plain).unwrap();
		assert_eq!(hash.as_bytes().len(), 32);
		assert!(
			!hash
				.as_bytes()
				.windows(plain.len())
				.any(|w| w == plain.as_bytes())
		);
	}

	#[test]
	fn the_adapter_is_usable_behind_the_port() {
		let hasher: &dyn SecretHasher = &Sha256SecretHasher;
		assert!(hasher.hash_client_secret("x").is_ok());
	}
}
