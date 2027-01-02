//! In-memory repositories over the transaction's copy of the state. They
//! reproduce the database constraints (unique cookie hash, one open session
//! per account and browser) so the contract is the same in both adapters.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::store::{State, lock_state};
use crate::authentication::domain::{
	AttemptKey, AuditRepository, AuthnAuditEvent, BROWSER_ACCOUNT_CONFLICT, BROWSER_SLOT_CONFLICT,
	BrowserIdHash, COOKIE_CONFLICT, EmailCode, EmailCodeRepository, KnownBrowser,
	KnownBrowserRepository, LockoutPolicy, LoginAttemptRepository, PasswordRecovery, PendingLogin,
	PendingLoginHash, PendingLoginRepository, RecoveryHash, RecoveryRepository, SendLimit, Session,
	SessionCookieHash, SessionId, SessionRepository, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

type Staged = Arc<Mutex<State>>;

pub(super) struct MemSessions(Staged);
pub(super) struct MemKnownBrowsers(Staged);
pub(super) struct MemLoginAttempts(Staged);
pub(super) struct MemPendingLogins(Staged);
pub(super) struct MemRecoveries(Staged);
pub(super) struct MemEmailCodes(Staged);
pub(super) struct MemAudit(Staged);

impl MemAudit {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

/// Removes the first `limit` rows that match; returns how many.
fn remove_at_most<T>(rows: &mut Vec<T>, limit: usize, expired: impl Fn(&T) -> bool) -> u64 {
	let mut removed = 0;
	rows.retain(|row| {
		let remove = removed < limit && expired(row);
		removed += usize::from(remove);
		!remove
	});
	removed as u64
}

#[async_trait]
impl AuditRepository for MemAudit {
	async fn append(&mut self, event: &AuthnAuditEvent) -> Result<(), DomainError> {
		lock_state(&self.0)?.audit.push(event.clone());
		Ok(())
	}
}

impl MemSessions {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

impl MemKnownBrowsers {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

impl MemLoginAttempts {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

impl MemPendingLogins {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

impl MemRecoveries {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

impl MemEmailCodes {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

/// Oldest first; ties broken by `sid` so the order is deterministic.
fn oldest_first(mut sessions: Vec<Session>) -> Vec<Session> {
	sessions.sort_by(|a, b| {
		a.created_at()
			.cmp(&b.created_at())
			.then_with(|| a.sid().as_str().cmp(b.sid().as_str()))
	});
	sessions
}

#[async_trait]
impl SessionRepository for MemSessions {
	async fn lock_browser(&mut self, _browser: &BrowserIdHash) -> Result<(), DomainError> {
		// The store lock already serializes the transactions.
		Ok(())
	}

	async fn find_by_id(&mut self, sid: &SessionId) -> Result<Option<Session>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state.sessions.iter().find(|s| s.sid() == sid).cloned())
	}

	async fn find_by_cookie(
		&mut self,
		cookie: &SessionCookieHash,
	) -> Result<Option<Session>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.sessions
			.iter()
			.find(|s| s.cookie_hash().matches(cookie))
			.cloned())
	}

	async fn open_of_browser(
		&mut self,
		browser: &BrowserIdHash,
	) -> Result<Vec<Session>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(oldest_first(
			state
				.sessions
				.iter()
				.filter(|s| s.browser() == browser && s.closed().is_none())
				.cloned()
				.collect(),
		))
	}

	async fn open_of_subject(&mut self, sub: &Subject) -> Result<Vec<Session>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(oldest_first(
			state
				.sessions
				.iter()
				.filter(|s| s.sub() == sub && s.closed().is_none())
				.cloned()
				.collect(),
		))
	}

	async fn save(&mut self, session: &Session) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		let others = || state.sessions.iter().filter(|s| s.sid() != session.sid());
		if others().any(|s| s.cookie_hash().matches(session.cookie_hash())) {
			return Err(DomainError::conflict(COOKIE_CONFLICT));
		}
		if session.closed().is_none()
			&& others().any(|s| {
				s.closed().is_none() && s.browser() == session.browser() && s.sub() == session.sub()
			}) {
			return Err(DomainError::conflict(BROWSER_ACCOUNT_CONFLICT));
		}
		if session.closed().is_none()
			&& others().any(|s| {
				s.closed().is_none()
					&& s.browser() == session.browser()
					&& s.slot() == session.slot()
			}) {
			return Err(DomainError::conflict(BROWSER_SLOT_CONFLICT));
		}
		match state.sessions.iter_mut().find(|s| s.sid() == session.sid()) {
			Some(slot) => *slot = session.clone(),
			None => state.sessions.push(session.clone()),
		}
		Ok(())
	}

	async fn delete(&mut self, sid: &SessionId) -> Result<bool, DomainError> {
		let mut state = lock_state(&self.0)?;
		let before = state.sessions.len();
		state.sessions.retain(|s| s.sid() != sid);
		Ok(state.sessions.len() < before)
	}

	async fn pending_removal(
		&mut self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<Session>, DomainError> {
		let state = lock_state(&self.0)?;
		let mut due = oldest_first(
			state
				.sessions
				.iter()
				.filter(|s| s.closed().is_some() || s.is_expired_at(now))
				.cloned()
				.collect(),
		);
		due.truncate(limit);
		Ok(due)
	}
}

#[async_trait]
impl KnownBrowserRepository for MemKnownBrowsers {
	async fn find(
		&mut self,
		sub: &Subject,
		browser: &BrowserIdHash,
	) -> Result<Option<KnownBrowser>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.known_browsers
			.iter()
			.find(|k| k.sub() == sub && k.browser() == browser)
			.cloned())
	}

	async fn save(&mut self, known: &KnownBrowser) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		match state
			.known_browsers
			.iter_mut()
			.find(|k| k.sub() == known.sub() && k.browser() == known.browser())
		{
			Some(slot) => *slot = known.clone(),
			None => state.known_browsers.push(known.clone()),
		}
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		Ok(remove_at_most(&mut state.known_browsers, limit, |k| {
			k.expires_at().is_before(now)
		}))
	}
}

#[async_trait]
impl LoginAttemptRepository for MemLoginAttempts {
	async fn lock_pair(&mut self, _key: &AttemptKey) -> Result<(), DomainError> {
		// The store lock already serializes the transactions.
		Ok(())
	}

	async fn add_failure(&mut self, key: &AttemptKey, at: Timestamp) -> Result<(), DomainError> {
		lock_state(&self.0)?.failures.push((key.clone(), at));
		Ok(())
	}

	async fn count_failures_after(
		&mut self,
		key: &AttemptKey,
		since: Timestamp,
	) -> Result<usize, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.failures
			.iter()
			.filter(|(failed, at)| failed == key && at.is_after(since))
			.count())
	}

	async fn prune_failures(
		&mut self,
		key: &AttemptKey,
		until: Timestamp,
	) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		let before = state.failures.len();
		state
			.failures
			.retain(|(failed, at)| failed != key || at.is_after(until));
		Ok((before - state.failures.len()) as u64)
	}

	async fn block(&mut self, key: &AttemptKey, until: Timestamp) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		match state.blocks.iter_mut().find(|(blocked, _)| blocked == key) {
			Some((_, current)) => {
				if until.is_after(*current) {
					*current = until;
				}
			}
			None => state.blocks.push((key.clone(), until)),
		}
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		let window_start = LockoutPolicy::window_start(now);
		let failures = remove_at_most(&mut state.failures, limit, |(_, at)| {
			!at.is_after(window_start)
		});
		let blocks = remove_at_most(&mut state.blocks, limit, |(_, until)| !until.is_after(now));
		Ok(failures + blocks)
	}
}

#[async_trait]
impl PendingLoginRepository for MemPendingLogins {
	async fn save(&mut self, pending: &PendingLogin) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		if state
			.pending_logins
			.iter()
			.any(|stored| stored.hash().matches(pending.hash()))
		{
			return Err(DomainError::unavailable("the pending login already exists"));
		}
		state.pending_logins.push(pending.clone());
		Ok(())
	}

	async fn find(&mut self, hash: &PendingLoginHash) -> Result<Option<PendingLogin>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.pending_logins
			.iter()
			.find(|stored| stored.hash().matches(hash))
			.cloned())
	}

	async fn delete(&mut self, hash: &PendingLoginHash) -> Result<bool, DomainError> {
		let mut state = lock_state(&self.0)?;
		let before = state.pending_logins.len();
		state
			.pending_logins
			.retain(|stored| !stored.hash().matches(hash));
		Ok(state.pending_logins.len() != before)
	}

	async fn delete_of_account(
		&mut self,
		sub: &Subject,
		until: Option<Timestamp>,
	) -> Result<(), DomainError> {
		lock_state(&self.0)?.pending_logins.retain(|stored| {
			stored.sub() != sub || until.is_some_and(|until| until.is_before(stored.created_at()))
		});
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		Ok(remove_at_most(&mut state.pending_logins, limit, |stored| {
			!stored.is_valid_at(now)
		}))
	}
}

#[async_trait]
impl RecoveryRepository for MemRecoveries {
	async fn save(&mut self, recovery: &PasswordRecovery) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		match state
			.recoveries
			.iter_mut()
			.find(|stored| stored.hash().matches(recovery.hash()))
		{
			Some(stored) => *stored = recovery.clone(),
			None => state.recoveries.push(recovery.clone()),
		}
		Ok(())
	}

	async fn find(&mut self, hash: &RecoveryHash) -> Result<Option<PasswordRecovery>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.recoveries
			.iter()
			.find(|stored| stored.hash().matches(hash))
			.cloned())
	}

	async fn delete(&mut self, hash: &RecoveryHash) -> Result<bool, DomainError> {
		let mut state = lock_state(&self.0)?;
		let before = state.recoveries.len();
		state
			.recoveries
			.retain(|stored| !stored.hash().matches(hash));
		Ok(state.recoveries.len() != before)
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		Ok(remove_at_most(&mut state.recoveries, limit, |stored| {
			!stored.is_valid_at(now)
		}))
	}
}

#[async_trait]
impl EmailCodeRepository for MemEmailCodes {
	async fn lock_account(&mut self, _sub: &Subject) -> Result<(), DomainError> {
		// The store lock already serializes the transactions.
		Ok(())
	}

	async fn find(&mut self, sub: &Subject) -> Result<Option<EmailCode>, DomainError> {
		let state = lock_state(&self.0)?;
		Ok(state
			.email_codes
			.iter()
			.find(|code| code.sub() == sub)
			.cloned())
	}

	async fn save(&mut self, code: &EmailCode) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		match state
			.email_codes
			.iter_mut()
			.find(|stored| stored.sub() == code.sub())
		{
			Some(stored) => *stored = code.clone(),
			None => state.email_codes.push(code.clone()),
		}
		Ok(())
	}

	async fn delete(&mut self, sub: &Subject) -> Result<bool, DomainError> {
		let mut state = lock_state(&self.0)?;
		let before = state.email_codes.len();
		state.email_codes.retain(|code| code.sub() != sub);
		Ok(state.email_codes.len() != before)
	}

	async fn record_send(&mut self, sub: &Subject, at: Timestamp) -> Result<(), DomainError> {
		lock_state(&self.0)?.email_sends.push((sub.clone(), at));
		Ok(())
	}

	async fn sends_after(
		&mut self,
		sub: &Subject,
		since: Timestamp,
	) -> Result<Vec<Timestamp>, DomainError> {
		let state = lock_state(&self.0)?;
		let mut sends: Vec<Timestamp> = state
			.email_sends
			.iter()
			.filter(|(sent_to, at)| sent_to == sub && at.is_after(since))
			.map(|(_, at)| *at)
			.collect();
		sends.sort();
		Ok(sends)
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let mut state = lock_state(&self.0)?;
		let codes = remove_at_most(&mut state.email_codes, limit, |code| code.is_dead_at(now));
		let window_start = SendLimit::window_start(now);
		let sends = remove_at_most(&mut state.email_sends, limit, |(_, at)| {
			!at.is_after(window_start)
		});
		Ok(codes + sends)
	}
}
