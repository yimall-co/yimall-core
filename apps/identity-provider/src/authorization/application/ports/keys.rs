//! Anti-corruption ports over `key-management`: it signs and decrypts with the
//! keys of the Identity Provider and publishes their public part.

use async_trait::async_trait;
use thiserror::Error;

use super::{JwkSet, SigningAlg};
use crate::shared_kernel::DomainError;

#[async_trait]
pub trait TokenSigner: Send + Sync {
	/// A compact JWS over the serialized claims. Any refusal is
	/// `unavailable`: nothing is issued without a signature (BR-027).
	async fn sign(
		&self,
		alg: SigningAlg,
		typ: Option<&str>,
		claims: &[u8],
	) -> Result<String, DomainError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DecryptError {
	/// FR-024: `invalid_request_object`.
	#[error("the request object cannot be decrypted")]
	Rejected,
	/// FR-121.
	#[error("decryption is not available")]
	Unavailable,
}

#[async_trait]
pub trait RequestObjectDecrypter: Send + Sync {
	async fn decrypt(&self, jwe: &str) -> Result<Vec<u8>, DecryptError>;
}

#[async_trait]
pub trait IssuerKeys: Send + Sync {
	/// The published JWKS of the Identity Provider.
	async fn published(&self) -> Result<JwkSet, DomainError>;
}
