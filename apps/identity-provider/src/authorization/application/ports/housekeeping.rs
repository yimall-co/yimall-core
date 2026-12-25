//! Purge of the transient state that expired and has no further value.
//!
//! Token records (access tokens, families, refresh token digests, redeemed
//! codes) and audit events are kept indefinitely (BR-023).

use async_trait::async_trait;

use crate::shared_kernel::{DomainError, Timestamp};

/// Rows removed by one run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeReport {
	pub pending_requests: u64,
	/// Never redeemed, so nothing was issued with them.
	pub unredeemed_codes: u64,
	pub used_assertions: u64,
	pub token_attempts: u64,
}

#[async_trait]
pub trait HousekeepingStore: Send + Sync {
	async fn purge_expired(&self, now: Timestamp) -> Result<PurgeReport, DomainError>;
}
