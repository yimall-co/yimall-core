//! In-memory store: implements `UnitOfWork`, `SessionQueries` and
//! `LockoutQueries`.
//!
//! A transaction takes an asynchronous lock that serializes all of them (that
//! is why the advisory locks of the interface are a no-op here), works on a
//! **copy** of the state and only publishes it on commit: dropping it without
//! committing is the rollback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use super::repositories::{
	MemAudit, MemEmailCodes, MemKnownBrowsers, MemLoginAttempts, MemPendingLogins, MemRecoveries,
	MemSessions,
};
use crate::authentication::application::ports::{
	AUDIT_PAGE_SIZE, AuditEventFilter, AuditEventPage, AuditQueries, LockoutQueries,
	SessionQueries, SessionView, Transaction, UnitOfWork,
};
use crate::authentication::domain::{
	AttemptKey, AuditRepository, AuthnAuditEvent, BrowserIdHash, EmailCode, EmailCodeRepository,
	KnownBrowser, KnownBrowserRepository, LoginAttemptRepository, PasswordRecovery, PendingLogin,
	PendingLoginRepository, RecoveryRepository, Session, SessionCookieHash, SessionRepository,
	SlotCookie, Subject,
};
use crate::outbox::{EventId, MemoryOutbox, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::{DomainError, Timestamp};

/// Committed state.
#[derive(Clone, Default)]
pub(super) struct State {
	pub(super) sessions: Vec<Session>,
	pub(super) known_browsers: Vec<KnownBrowser>,
	/// One entry per failed attempt of a pair (US-010).
	pub(super) failures: Vec<(AttemptKey, Timestamp)>,
	/// End of the block of each blocked pair.
	pub(super) blocks: Vec<(AttemptKey, Timestamp)>,
	/// Logins waiting for their second factor or enrollment (US-004, US-005).
	pub(super) pending_logins: Vec<PendingLogin>,
	/// Password recoveries in progress (US-009).
	pub(super) recoveries: Vec<PasswordRecovery>,
	/// The live email code of each account (at most one, FR-031).
	pub(super) email_codes: Vec<EmailCode>,
	/// Every send of an email code, whatever its purpose (BR-029).
	pub(super) email_sends: Vec<(Subject, Timestamp)>,
	/// The local audit trail, in order of recording (US-013).
	pub(super) audit: Vec<AuthnAuditEvent>,
}

#[derive(Default)]
struct Shared {
	/// Serializes the transactions: taken in `begin` and released on commit or
	/// discard.
	gate: Arc<AsyncMutex<()>>,
	state: Mutex<State>,
	/// Outbox of the context (ADR-004): its events are inserted on commit.
	outbox: MemoryOutbox,
	fail_next_commit: AtomicBool,
}

pub(super) fn lock_state(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, DomainError> {
	state
		.lock()
		.map_err(|_| DomainError::unavailable("the in-memory store became unusable"))
}

/// In-memory store. Cloning it shares the state.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// The outbox of this store (for the relay and the tests). Cloning it
	/// shares the state.
	pub fn outbox(&self) -> MemoryOutbox {
		self.shared.outbox.clone()
	}

	/// Tests only: makes the next `commit` fail with `DomainError::Unavailable`
	/// without saving anything. Single use.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let guard = Arc::clone(&self.shared.gate).lock_owned().await;
		let staged = Arc::new(Mutex::new(lock_state(&self.shared.state)?.clone()));
		Ok(Box::new(MemoryTransaction {
			sessions: MemSessions::new(Arc::clone(&staged)),
			known_browsers: MemKnownBrowsers::new(Arc::clone(&staged)),
			login_attempts: MemLoginAttempts::new(Arc::clone(&staged)),
			pending_logins: MemPendingLogins::new(Arc::clone(&staged)),
			recoveries: MemRecoveries::new(Arc::clone(&staged)),
			email_codes: MemEmailCodes::new(Arc::clone(&staged)),
			audit: MemAudit::new(Arc::clone(&staged)),
			outbox: OutboxOverlay {
				pending: Vec::new(),
			},
			staged,
			shared: Arc::clone(&self.shared),
			_guard: guard,
		}))
	}
}

/// Reads over the **committed** state, without taking the transaction lock
/// (they do not wait for writers).
#[async_trait]
impl SessionQueries for InMemoryStore {
	async fn find_valid_by_cookie(
		&self,
		cookie: &SessionCookieHash,
		now: Timestamp,
	) -> Result<Option<SessionView>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.sessions
			.iter()
			.find(|s| s.cookie_hash().matches(cookie) && s.is_valid_at(now))
			.map(SessionView::of))
	}

	async fn valid_sessions_of_cookies(
		&self,
		cookies: &[SlotCookie],
		now: Timestamp,
	) -> Result<Vec<SessionView>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<&Session> = state
			.sessions
			.iter()
			.filter(|s| s.is_valid_at(now) && cookies.iter().any(|cookie| cookie.opens(s)))
			.collect();
		found.sort_by(|a, b| {
			a.created_at()
				.cmp(&b.created_at())
				.then_with(|| a.sid().as_str().cmp(b.sid().as_str()))
		});
		Ok(found.into_iter().map(SessionView::of).collect())
	}

	async fn is_known_browser(
		&self,
		sub: &Subject,
		browser: &BrowserIdHash,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.known_browsers
			.iter()
			.any(|k| k.sub() == sub && k.browser() == browser && k.is_known_at(now)))
	}
}

/// Lockout reads over the **committed** state.
#[async_trait]
impl LockoutQueries for InMemoryStore {
	async fn blocked_until(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<Timestamp>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.blocks
			.iter()
			.find(|(blocked, until)| blocked == key && until.is_after(now))
			.map(|(_, until)| *until))
	}
}

/// Reads of the audit trail over the **committed** state.
#[async_trait]
impl AuditQueries for InMemoryStore {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		// Newest first; at an equal instant, the last recorded.
		let mut found: Vec<(usize, &AuthnAuditEvent)> = state
			.audit
			.iter()
			.enumerate()
			.filter(|(_, event)| matches(event, filter))
			.collect();
		found.sort_by(|(ia, a), (ib, b)| {
			b.occurred_at()
				.epoch_secs()
				.cmp(&a.occurred_at().epoch_secs())
				.then(ib.cmp(ia))
		});
		let skip = (page.max(1) as usize - 1).saturating_mul(AUDIT_PAGE_SIZE);
		let events: Vec<AuthnAuditEvent> = found
			.iter()
			.skip(skip)
			.take(AUDIT_PAGE_SIZE)
			.map(|(_, event)| (*event).clone())
			.collect();
		let has_more = found.len() > skip + events.len();
		Ok(AuditEventPage { events, has_more })
	}
}

fn matches(event: &AuthnAuditEvent, filter: &AuditEventFilter) -> bool {
	filter.kind.is_none_or(|kind| event.kind() == kind)
		&& filter
			.subject
			.as_ref()
			.is_none_or(|sub| event.subject() == Some(sub))
		&& filter
			.from
			.is_none_or(|from| !event.occurred_at().is_before(from))
		&& filter.to.is_none_or(|to| !event.occurred_at().is_after(to))
}

/// Outbox events written in the transaction: they are inserted on commit,
/// together with the state.
struct OutboxOverlay {
	pending: Vec<(EventId, NewOutboxMessage)>,
}

#[async_trait]
impl OutboxWriter for OutboxOverlay {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		let id = EventId::generate()?;
		self.pending.push((id.clone(), message));
		Ok(id)
	}
}

struct MemoryTransaction {
	sessions: MemSessions,
	known_browsers: MemKnownBrowsers,
	login_attempts: MemLoginAttempts,
	pending_logins: MemPendingLogins,
	recoveries: MemRecoveries,
	email_codes: MemEmailCodes,
	audit: MemAudit,
	outbox: OutboxOverlay,
	staged: Arc<Mutex<State>>,
	shared: Arc<Shared>,
	_guard: OwnedMutexGuard<()>,
}

#[async_trait]
impl Transaction for MemoryTransaction {
	fn sessions(&mut self) -> &mut dyn SessionRepository {
		&mut self.sessions
	}

	fn known_browsers(&mut self) -> &mut dyn KnownBrowserRepository {
		&mut self.known_browsers
	}

	fn login_attempts(&mut self) -> &mut dyn LoginAttemptRepository {
		&mut self.login_attempts
	}

	fn pending_logins(&mut self) -> &mut dyn PendingLoginRepository {
		&mut self.pending_logins
	}

	fn recoveries(&mut self) -> &mut dyn RecoveryRepository {
		&mut self.recoveries
	}

	fn email_codes(&mut self) -> &mut dyn EmailCodeRepository {
		&mut self.email_codes
	}

	fn audit(&mut self) -> &mut dyn AuditRepository {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		if self.shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable(
				"the in-memory store rejected the commit",
			));
		}
		let staged = lock_state(&self.staged)?.clone();
		*lock_state(&self.shared.state)? = staged;
		for (event_id, message) in &self.outbox.pending {
			self.shared
				.outbox
				.append(event_id.clone(), message.clone())?;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[tokio::test]
	async fn a_forced_commit_failure_is_unavailable_and_single_use() {
		let store = InMemoryStore::new();
		store.fail_next_commit();
		let tx = store.begin().await.unwrap();
		assert!(matches!(
			tx.commit().await,
			Err(DomainError::Unavailable { .. })
		));
		store.begin().await.unwrap().commit().await.unwrap();
	}

	#[tokio::test]
	async fn transactions_are_serialized_until_the_previous_one_ends() {
		let store = InMemoryStore::new();
		let first = store.begin().await.unwrap();
		let waiting = tokio::time::timeout(std::time::Duration::from_millis(50), store.begin());
		assert!(waiting.await.is_err(), "the second one must not start");
		drop(first);
		assert!(store.begin().await.is_ok());
	}
}
