//! Public keys of a client, by value or by `jwks_uri` (decision D-06).

use async_trait::async_trait;
use thiserror::Error;

use super::{ClientKeys, JwkSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClientKeysError {
	#[error("the client has no registered keys")]
	NoKeys,
	/// The `jwks_uri` could not be fetched. A stale copy is never used.
	#[error("the keys of the client are not available")]
	Unavailable,
}

#[async_trait]
pub trait ClientKeyResolver: Send + Sync {
	/// The keys, cached while they are fresh.
	async fn keys(&self, source: &ClientKeys) -> Result<JwkSet, ClientKeysError>;

	/// Fetches again because the cached keys did not serve (the client may
	/// have rotated them). `None` when there is nothing newer to get: keys by
	/// value, or a fetch made too recently.
	async fn refresh(&self, source: &ClientKeys) -> Result<Option<JwkSet>, ClientKeysError>;
}
