//! Records failed attempts and blocks the pair at the tenth failure inside the
//! sliding window (US-010: FR-070, BR-011, BR-029).
//!
//! Failures are committed in their own transaction, whatever happens to the
//! request that caused them. The audit event of the refusal, and the one of
//! the lockout if this failure blocked the pair, are written in that same
//! transaction (FR-085, FR-106): the counter and its audit commit together.

use super::audit_trail::record;
use crate::authentication::application::ports::UnitOfWork;
use crate::authentication::domain::{AttemptKey, AuthnAuditEvent, LockoutPolicy};
use crate::shared_kernel::{DomainError, Timestamp};

/// Records one failure of `key` at `now`, with the audit event `rejection` of
/// the refused credential. Returns the end of the block if this failure
/// blocked the pair.
pub async fn record_failure(
	unit_of_work: &dyn UnitOfWork,
	key: &AttemptKey,
	now: Timestamp,
	rejection: AuthnAuditEvent,
) -> Result<Option<Timestamp>, DomainError> {
	let mut tx = unit_of_work.begin().await?;
	let attempts = tx.login_attempts();
	attempts.lock_pair(key).await?;
	let window_start = LockoutPolicy::window_start(now);
	attempts.prune_failures(key, window_start).await?;
	attempts.add_failure(key, now).await?;
	let failures = attempts.count_failures_after(key, window_start).await?;
	let blocked = if LockoutPolicy::blocks(failures) {
		let until = LockoutPolicy::block_until(now);
		attempts.block(key, until).await?;
		Some(until)
	} else {
		None
	};
	let lockout = rejection.blocked();
	record(tx.as_mut(), rejection).await?;
	if blocked.is_some() {
		record(tx.as_mut(), lockout).await?;
	}
	tx.commit().await?;
	Ok(blocked)
}
