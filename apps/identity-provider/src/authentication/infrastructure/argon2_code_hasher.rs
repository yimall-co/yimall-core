//! Argon2id hasher of the email one-time codes (section 12: the code is never
//! stored in clear). The parameters are the minimum the SPEC fixes for
//! passwords (BR-026: 19 MiB, 2 iterations, parallelism 1); for the codes the
//! SPEC states none, so this is the conservative choice taken from
//! `identity-and-accounts` (provisional, listed as a doubt). The work runs in a
//! blocking thread so it does not stall the async executor.

use argon2::password_hash::Error as PhcError;
use argon2::{Algorithm, Argon2, Params, PasswordHasher as _, PasswordVerifier as _, Version};
use async_trait::async_trait;

use crate::authentication::application::ports::{CodeHashError, CodeHasher};
use crate::authentication::domain::{CodeHash, SecretText};

const SALT_BYTES: usize = 16;
const MEMORY_KIB: u32 = 19 * 1024;
const ITERATIONS: u32 = 2;
const PARALLELISM: u32 = 1;

#[derive(Debug, Clone, Copy, Default)]
pub struct Argon2idCodeHasher;

impl Argon2idCodeHasher {
	pub fn new() -> Self {
		Self
	}

	fn hash_blocking(code: &str) -> Result<CodeHash, CodeHashError> {
		let params =
			Params::new(MEMORY_KIB, ITERATIONS, PARALLELISM, None).map_err(|_| CodeHashError)?;
		let mut salt = [0_u8; SALT_BYTES];
		getrandom::fill(&mut salt).map_err(|_| CodeHashError)?;
		let phc = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
			.hash_password_with_salt(code.as_bytes(), &salt)
			.map_err(|_| CodeHashError)?;
		CodeHash::restore(&phc.to_string()).map_err(|_| CodeHashError)
	}

	fn verify_blocking(code: &str, hash: &str) -> Result<bool, CodeHashError> {
		match Argon2::default().verify_password(code.as_bytes(), hash) {
			Ok(()) => Ok(true),
			Err(PhcError::PasswordInvalid) => Ok(false),
			Err(_) => Err(CodeHashError),
		}
	}
}

#[async_trait]
impl CodeHasher for Argon2idCodeHasher {
	async fn hash(&self, code: &SecretText) -> Result<CodeHash, CodeHashError> {
		let code = code.clone();
		tokio::task::spawn_blocking(move || Self::hash_blocking(code.expose()))
			.await
			.map_err(|_| CodeHashError)?
	}

	async fn verify(&self, code: &SecretText, hash: &CodeHash) -> Result<bool, CodeHashError> {
		let code = code.clone();
		let phc = hash.as_str().to_owned();
		tokio::task::spawn_blocking(move || Self::verify_blocking(code.expose(), &phc))
			.await
			.map_err(|_| CodeHashError)?
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[tokio::test]
	async fn it_hashes_with_argon2id_and_never_keeps_the_code() {
		let hasher = Argon2idCodeHasher::new();
		let hash = hasher.hash(&SecretText::new("493027")).await.unwrap();
		assert!(hash.as_str().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
		assert!(!hash.as_str().contains("493027"));
		let other = hasher.hash(&SecretText::new("493027")).await.unwrap();
		assert_ne!(hash.as_str(), other.as_str(), "the salt is random");
	}

	#[tokio::test]
	async fn it_accepts_the_right_code_and_rejects_another() {
		let hasher = Argon2idCodeHasher::new();
		let hash = hasher.hash(&SecretText::new("493027")).await.unwrap();
		assert_eq!(
			hasher.verify(&SecretText::new("493027"), &hash).await,
			Ok(true)
		);
		assert_eq!(
			hasher.verify(&SecretText::new("493028"), &hash).await,
			Ok(false)
		);
		let broken = CodeHash::restore("not-a-phc-string").unwrap();
		assert_eq!(
			hasher.verify(&SecretText::new("493027"), &broken).await,
			Err(CodeHashError)
		);
	}
}
