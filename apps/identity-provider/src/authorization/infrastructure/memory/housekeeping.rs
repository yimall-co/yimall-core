//! Purge of the in-memory state, with the rules of the PostgreSQL adapter.

use async_trait::async_trait;

use super::store::InMemoryStore;
use crate::authorization::application::ports::{HousekeepingStore, PurgeReport};
use crate::authorization::domain::FAILURE_WINDOW_SECS;
use crate::shared_kernel::{DomainError, Timestamp};

/// Removes what `keep` rejects and says how many.
fn purge<T>(items: &mut Vec<T>, keep: impl Fn(&T) -> bool) -> u64 {
	let before = items.len();
	items.retain(keep);
	(before - items.len()) as u64
}

#[async_trait]
impl HousekeepingStore for InMemoryStore {
	async fn purge_expired(&self, now: Timestamp) -> Result<PurgeReport, DomainError> {
		// The lock of the transactions: a commit cannot bring back the rows.
		let _gate = self.gate().await;
		let since = now.plus_secs(-FAILURE_WINDOW_SECS);
		let mut state = self.state()?;
		Ok(PurgeReport {
			// Both kinds of pending request of the browser.
			pending_requests: purge(&mut state.pending_requests, |r| r.is_alive_at(now))
				+ purge(&mut state.logout_requests, |r| r.is_alive_at(now)),
			unredeemed_codes: purge(&mut state.codes, |c| {
				c.data().redeemed_at.is_some() || now.is_before(c.data().expires_at)
			}),
			used_assertions: purge(&mut state.assertions, |a| now.is_before(a.expires_at())),
			token_attempts: purge(&mut state.attempts, |a| {
				a.retry_after(now).is_some() || a.failures().iter().any(|at| !at.is_before(since))
			}),
		})
	}
}
