//! Signatures of a client and encryption for it, with its registered keys.

use std::sync::Arc;

use thiserror::Error;

use super::ports::{
	ClientKeyResolver, ClientKeys, ClientKeysError, Encryption, Jose, JoseError, SigningAlg,
	VerifiedJws,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClientCryptoError {
	#[error("the signature of the client is not valid")]
	Invalid,
	#[error("the keys of the client are not available")]
	KeysUnavailable,
	#[error("cannot encrypt for the client")]
	CannotEncrypt,
}

fn keys_error(error: ClientKeysError, without_keys: ClientCryptoError) -> ClientCryptoError {
	match error {
		ClientKeysError::NoKeys => without_keys,
		ClientKeysError::Unavailable => ClientCryptoError::KeysUnavailable,
	}
}

/// When the cached keys do not serve, they are fetched once more: the client
/// may have rotated them.
#[derive(Clone)]
pub struct ClientCrypto {
	jose: Arc<dyn Jose>,
	keys: Arc<dyn ClientKeyResolver>,
}

impl ClientCrypto {
	pub fn new(jose: Arc<dyn Jose>, keys: Arc<dyn ClientKeyResolver>) -> Self {
		Self { jose, keys }
	}

	/// Verifies a JWS signed by the client (request object or
	/// `client_assertion`). The claims are for the caller to check.
	pub async fn verify(
		&self,
		compact: &str,
		source: &ClientKeys,
		allowed: &[SigningAlg],
	) -> Result<VerifiedJws, ClientCryptoError> {
		// Refused before any download: it cannot succeed with any key.
		let header = self
			.jose
			.header(compact)
			.map_err(|_| ClientCryptoError::Invalid)?;
		if !SigningAlg::parse(&header.alg).is_some_and(|alg| allowed.contains(&alg)) {
			return Err(ClientCryptoError::Invalid);
		}
		let invalid = ClientCryptoError::Invalid;
		let keys = self
			.keys
			.keys(source)
			.await
			.map_err(|error| keys_error(error, invalid))?;
		match self.jose.verify(compact, &keys, allowed) {
			Ok(verified) => return Ok(verified),
			Err(JoseError::UnknownKey) => {}
			// Without `kid`, a new key shows as a bad signature.
			Err(JoseError::Signature) if header.kid.is_none() => {}
			Err(_) => return Err(invalid),
		}
		let newer = self
			.keys
			.refresh(source)
			.await
			.map_err(|error| keys_error(error, invalid))?
			.ok_or(invalid)?;
		self.jose
			.verify(compact, &newer, allowed)
			.map_err(|_| invalid)
	}

	/// A JWE for the client (ID token or userinfo, FR-078, FR-087). `cty` is
	/// `JWT` when the payload is a signed token.
	pub async fn encrypt(
		&self,
		payload: &[u8],
		cty: Option<&str>,
		with: Encryption,
		source: &ClientKeys,
	) -> Result<String, ClientCryptoError> {
		let cannot = ClientCryptoError::CannotEncrypt;
		let keys = self
			.keys
			.keys(source)
			.await
			.map_err(|error| keys_error(error, cannot))?;
		match self.jose.encrypt(payload, cty, with, &keys) {
			Ok(jwe) => return Ok(jwe),
			Err(JoseError::NoEncryptionKey) => {}
			Err(_) => return Err(cannot),
		}
		let newer = self
			.keys
			.refresh(source)
			.await
			.map_err(|error| keys_error(error, cannot))?
			.ok_or(cannot)?;
		self.jose
			.encrypt(payload, cty, with, &newer)
			.map_err(|_| cannot)
	}
}
