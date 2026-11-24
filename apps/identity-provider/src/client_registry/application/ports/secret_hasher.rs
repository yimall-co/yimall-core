//! Puerto para convertir un valor en claro en su hash opaco.

use crate::client_registry::domain::{ClientSecretHash, TokenHash};
use crate::shared_kernel::DomainError;

/// Hashea los valores en claro que entran a la aplicación (secretos
/// generados o presentados por un cliente) antes de que lleguen al dominio
/// o al almacenamiento (NFR-002, NFR-009). El dominio solo ve hashes.
pub trait SecretHasher: Send + Sync {
	/// Hash de un `client_secret`.
	fn hash_client_secret(&self, secret: &str) -> Result<ClientSecretHash, DomainError>;

	/// Hash de un registration access token o de un initial access token.
	fn hash_token(&self, token: &str) -> Result<TokenHash, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fake;

	impl SecretHasher for Fake {
		fn hash_client_secret(&self, secret: &str) -> Result<ClientSecretHash, DomainError> {
			ClientSecretHash::from_bytes(secret.bytes().rev().collect())
		}

		fn hash_token(&self, token: &str) -> Result<TokenHash, DomainError> {
			TokenHash::from_bytes(token.bytes().rev().collect())
		}
	}

	// NFR-002 / NFR-009: el puerto convierte el valor en claro en un hash opaco
	#[test]
	fn the_port_turns_plaintext_into_opaque_hashes() {
		let hasher: &dyn SecretHasher = &Fake;
		assert!(hasher.hash_client_secret("abc").is_ok());
		assert!(hasher.hash_token("abc").is_ok());
		assert!(hasher.hash_token("").is_err());
	}
}
