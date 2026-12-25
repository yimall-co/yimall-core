//! Keys of a client, with the `jwks_uri` cache of decision D-06. The download
//! is the fetcher of `client-registry`, which carries the SSRF defences.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;

use crate::authorization::application::ports::{
	ClientKeyResolver, ClientKeys, ClientKeysError, Clock, JwkSet,
};
use crate::client_registry::application::ports::JwksFetcher;
use crate::client_registry::domain::AbsoluteUrl;
use crate::shared_kernel::Timestamp;

/// How long a downloaded JWKS is fresh (decision D-06).
pub const JWKS_TTL_SECS: i64 = 300;
/// Shortest time between two forced downloads of the same `jwks_uri`: a
/// request with an unknown `kid` is unauthenticated.
pub const JWKS_REFRESH_SECS: i64 = 30;
/// Most URIs kept at once.
const MAX_ENTRIES: usize = 1024;

struct Entry {
	keys: JwkSet,
	fetched_at: Timestamp,
	attempted_at: Timestamp,
}

pub struct CachingClientKeys {
	fetcher: Arc<dyn JwksFetcher>,
	clock: Arc<dyn Clock>,
	cache: Mutex<HashMap<String, Entry>>,
}

impl CachingClientKeys {
	pub fn new(fetcher: Arc<dyn JwksFetcher>, clock: Arc<dyn Clock>) -> Self {
		Self {
			fetcher,
			clock,
			cache: Mutex::new(HashMap::new()),
		}
	}

	fn cache(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
		self.cache.lock().unwrap_or_else(PoisonError::into_inner)
	}

	fn fresh(&self, uri: &str) -> Option<JwkSet> {
		let now = self.clock.now();
		self.cache()
			.get(uri)
			.filter(|entry| now.is_before(entry.fetched_at.plus_secs(JWKS_TTL_SECS)))
			.map(|entry| entry.keys.clone())
	}

	async fn download(&self, uri: &str) -> Result<JwkSet, ClientKeysError> {
		let url = AbsoluteUrl::parse(uri).map_err(|_| ClientKeysError::Unavailable)?;
		let jwks = self
			.fetcher
			.fetch(&url)
			.await
			.map_err(|_| ClientKeysError::Unavailable)?;
		let keys = JwkSet(jwks.as_value().clone());
		let now = self.clock.now();
		let mut cache = self.cache();
		if !cache.contains_key(uri) && cache.len() >= MAX_ENTRIES {
			let oldest = cache
				.iter()
				.min_by_key(|(_, entry)| entry.fetched_at.epoch_secs())
				.map(|(uri, _)| uri.clone());
			if let Some(oldest) = oldest {
				cache.remove(&oldest);
			}
		}
		cache.insert(
			uri.to_owned(),
			Entry {
				keys: keys.clone(),
				fetched_at: now,
				attempted_at: now,
			},
		);
		Ok(keys)
	}
}

#[async_trait]
impl ClientKeyResolver for CachingClientKeys {
	async fn keys(&self, source: &ClientKeys) -> Result<JwkSet, ClientKeysError> {
		match source {
			ClientKeys::None => Err(ClientKeysError::NoKeys),
			ClientKeys::Inline(value) => Ok(JwkSet(value.clone())),
			ClientKeys::Uri(uri) => match self.fresh(uri) {
				Some(keys) => Ok(keys),
				None => self.download(uri).await,
			},
		}
	}

	async fn refresh(&self, source: &ClientKeys) -> Result<Option<JwkSet>, ClientKeysError> {
		let ClientKeys::Uri(uri) = source else {
			return Ok(None);
		};
		{
			let now = self.clock.now();
			if let Some(entry) = self.cache().get_mut(uri) {
				if now.is_before(entry.attempted_at.plus_secs(JWKS_REFRESH_SECS)) {
					return Ok(None);
				}
				entry.attempted_at = now;
			}
		}
		self.download(uri).await.map(Some)
	}
}
