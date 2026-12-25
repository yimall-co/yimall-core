//! JOSE with RustCrypto (RFC 7515, 7516, 7517, 7518, 8037) for keys of
//! others.

mod jwe;
mod jwk;
mod jws;

use std::sync::Arc;

use crate::authorization::application::ports::{
	Encryption, Entropy, Jose, JoseError, JwkSet, JwsHeader, SigningAlg, VerifiedJws,
};

pub use jwe::a128cbc_hs256_encrypt;

#[derive(Clone)]
pub struct RustCryptoClientJose {
	entropy: Arc<dyn Entropy>,
}

impl RustCryptoClientJose {
	pub fn new(entropy: Arc<dyn Entropy>) -> Self {
		Self { entropy }
	}
}

impl Jose for RustCryptoClientJose {
	fn header(&self, compact: &str) -> Result<JwsHeader, JoseError> {
		jws::header(compact)
	}

	fn verify(
		&self,
		compact: &str,
		keys: &JwkSet,
		allowed: &[SigningAlg],
	) -> Result<VerifiedJws, JoseError> {
		jws::verify(compact, keys, allowed)
	}

	fn unsigned(&self, compact: &str) -> Result<Vec<u8>, JoseError> {
		jws::unsigned(compact)
	}

	fn encrypt(
		&self,
		payload: &[u8],
		cty: Option<&str>,
		with: Encryption,
		keys: &JwkSet,
	) -> Result<String, JoseError> {
		jwe::encrypt(self.entropy.as_ref(), payload, cty, with, keys)
	}
}
