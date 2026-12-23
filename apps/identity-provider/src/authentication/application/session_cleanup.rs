//! Closing of the expired sessions and removal of the ended ones (FR-051,
//! FR-053, BR-006, BR-020, BR-026), and purge of the expired transient state
//! of the context (section 12).
//!
//! When rows are deleted (the SPEC says a closed or expired session is deleted
//! and also that `authorization` must be told its `sid` and cause):
//!
//! - an **open** session past its idle or absolute limit stays as it is until
//!   the maintenance closes it with cause `expiration`; it is already invalid
//!   for every use, so nothing depends on the delay;
//! - a **closed** row (by logout, by freeing a slot, by expiration) is kept
//!   only while the notice to `authorization` is pending; once it answered,
//!   the row, with its IP and user agent, is deleted;
//! - a valid open session is never deleted.
//!
//! The notice is delivered at least once and in order of creation. Without an
//! answer from `authorization` the rows stay and the next run retries.

use super::audit_trail::{closing_event, record};
use super::flow::{LoginFlow, RequestError};
use crate::authentication::domain::{CloseCause, SessionId};

/// Rows handled per transaction by [`LoginFlow::clean_up_sessions`] unless the
/// caller asks otherwise.
pub const CLEANUP_BATCH: usize = 100;

/// Batches of [`LoginFlow::purge_expired_state`] in one run at most: a larger
/// backlog is left for the next one.
const MAX_PURGE_BATCHES: usize = 100;

/// What a maintenance run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
	/// Open sessions past their limit closed with cause `expiration`.
	pub expired: u64,
	/// Closed sessions announced to `authorization` and deleted.
	pub removed: u64,
	/// Closed sessions whose notice could not be delivered: they stay for the
	/// next run. At least that many when the run stopped early.
	pub pending: u64,
}

impl LoginFlow {
	/// Tells `authorization` that the session ended (FR-052, FR-053) and, only
	/// if it answered, deletes the row (FR-051, BR-020). `true` if both
	/// happened; otherwise the closed row stays for the maintenance.
	pub(super) async fn announce_and_remove(&self, sid: &SessionId, cause: CloseCause) -> bool {
		if !matches!(
			self.bounded(self.results.session_closed(sid, cause)).await,
			Some(Ok(()))
		) {
			return false;
		}
		let Ok(mut tx) = self.unit_of_work.begin().await else {
			return false;
		};
		if tx.sessions().delete(sid).await.is_err() {
			return false;
		}
		tx.commit().await.is_ok()
	}

	/// Closes the expired sessions with cause `expiration` and delivers the
	/// pending notices, deleting each row once `authorization` answered.
	/// `batch` rows per transaction (at least one). Stops at the first notice
	/// that gets no answer.
	pub async fn clean_up_sessions(&self, batch: usize) -> Result<CleanupReport, RequestError> {
		let batch = batch.max(1);
		let unavailable = |_| RequestError::Unavailable;
		let mut report = CleanupReport::default();
		loop {
			let now = self.clock.now();
			let mut tx = self.unit_of_work.begin().await.map_err(unavailable)?;
			let mut due = tx
				.sessions()
				.pending_removal(now, batch)
				.await
				.map_err(unavailable)?;
			for session in &mut due {
				if session.closed().is_none() {
					session.expire(now).map_err(|_| RequestError::Unavailable)?;
					tx.sessions().save(session).await.map_err(unavailable)?;
					// FR-085, FR-106: the expiration is audited with the IP and
					// user agent the session was opened with.
					record(
						tx.as_mut(),
						closing_event(session, CloseCause::Expiration, session.context(), now),
					)
					.await
					.map_err(unavailable)?;
					report.expired += 1;
				}
			}
			tx.commit().await.map_err(unavailable)?;
			let handled = due.len();
			let removed_before = report.removed;
			for (position, session) in due.iter().enumerate() {
				let Some((_, cause)) = session.closed() else {
					continue;
				};
				if self.announce_and_remove(session.sid(), cause).await {
					report.removed += 1;
				} else {
					report.pending += (handled - position) as u64;
					return Ok(report);
				}
			}
			// A full batch that removed nothing would repeat forever: stop.
			if handled < batch || report.removed == removed_before {
				return Ok(report);
			}
		}
	}

	/// Deletes the transient state that can no longer affect any decision
	/// (section 12): failures out of the window and ended blocks (BR-011),
	/// expired pending logins and password recoveries, dead email codes and
	/// sends out of the limit window (BR-008, BR-029) and browsers not known
	/// any more (BR-016). One transaction per batch of at most `batch` rows of
	/// each kind (at least one). No events. Returns the rows deleted.
	pub async fn purge_expired_state(&self, batch: usize) -> Result<u64, RequestError> {
		let batch = batch.max(1);
		let unavailable = |_| RequestError::Unavailable;
		// One instant for the whole run: what expires while it runs waits for
		// the next one, so the backlog is finite.
		let now = self.clock.now();
		let mut total = 0;
		for _ in 0..MAX_PURGE_BATCHES {
			let mut tx = self.unit_of_work.begin().await.map_err(unavailable)?;
			let attempts = tx.login_attempts().purge_expired(now, batch).await;
			let mut removed = attempts.map_err(unavailable)?;
			let pending = tx.pending_logins().purge_expired(now, batch).await;
			removed += pending.map_err(unavailable)?;
			let recoveries = tx.recoveries().purge_expired(now, batch).await;
			removed += recoveries.map_err(unavailable)?;
			let codes = tx.email_codes().purge_expired(now, batch).await;
			removed += codes.map_err(unavailable)?;
			let browsers = tx.known_browsers().purge_expired(now, batch).await;
			removed += browsers.map_err(unavailable)?;
			tx.commit().await.map_err(unavailable)?;
			total += removed;
			// Fewer than a batch in all means every kind is drained.
			if removed < batch as u64 {
				break;
			}
		}
		Ok(total)
	}
}
