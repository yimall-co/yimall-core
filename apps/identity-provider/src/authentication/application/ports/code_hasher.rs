//! Hashing of the one-time codes sent by email (BR-008, section 12: the code is
//! never stored in clear). Own port of this context: it shares no hasher with
//! `identity-and-accounts` (ADR-002).

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::{CodeHash, SecretText};

/// The hasher could not work (no randomness, bad parameters, malformed hash).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the code hasher is unavailable")]
pub struct CodeHashError;

#[async_trait]
pub trait CodeHasher: Send + Sync {
	async fn hash(&self, code: &SecretText) -> Result<CodeHash, CodeHashError>;

	/// Does `code` produce `hash`?
	async fn verify(&self, code: &SecretText, hash: &CodeHash) -> Result<bool, CodeHashError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn CodeHasher>();
	}
}
