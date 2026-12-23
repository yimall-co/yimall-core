//! Outbound port towards the leaked-password API (FR-064, FR-065, BR-010,
//! BR-028). The adapter answers with the k-anonymity range query: it sends only
//! the first 5 hexadecimal characters of the SHA-1 of the password, never the
//! password nor the full hash (FR-064).

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::SecretText;

/// The API gave no usable answer: it did not respond in 2 seconds, answered
/// with an error or with something unreadable, or the destination is not
/// allowed (FR-065). The caller falls back to the local list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the leaked-password API gave no answer")]
pub struct ProbeUnavailable;

#[async_trait]
pub trait LeakedPasswordProbe: Send + Sync {
	/// Is the password in the leaked-password API?
	async fn is_leaked(&self, password: &SecretText) -> Result<bool, ProbeUnavailable>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn LeakedPasswordProbe>();
	}
}
