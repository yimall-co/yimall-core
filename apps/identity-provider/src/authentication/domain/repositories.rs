//! Write ports of the context. They live in the domain and are used inside a
//! transaction (`UnitOfWork`). `find_*` and `open_*` read **for update**: only
//! a use case that mutates sessions calls them; reads without mutation go
//! through the query port of the application layer (CQRS-lite, ADR-002).
//! Locks are advisory and last until the end of the transaction.

use async_trait::async_trait;

use super::audit_event::AuthnAuditEvent;
use super::browser::{BrowserIdHash, KnownBrowser};
use super::email_code::EmailCode;
use super::lockout::AttemptKey;
use super::pending_login::{PendingLogin, PendingLoginHash};
use super::recovery::{PasswordRecovery, RecoveryHash};
use super::session::Session;
use super::session_token::{SessionCookieHash, SessionId};
use super::subject::Subject;
use crate::shared_kernel::{DomainError, Timestamp};

/// Detail of `DomainError::Conflict` when `save` finds another session with the
/// same cookie hash.
pub const COOKIE_CONFLICT: &str = "session_cookie";
/// Detail of `DomainError::Conflict` when `save` finds another open session of
/// the same account in the same browser (one per account and browser, FR-047).
pub const BROWSER_ACCOUNT_CONFLICT: &str = "browser_account";
/// Detail of `DomainError::Conflict` when `save` finds another open session of
/// the same browser in the same slot (one open session per slot, BR-007).
pub const BROWSER_SLOT_CONFLICT: &str = "browser_slot";

#[async_trait]
pub trait SessionRepository: Send {
	/// Advisory lock per browser: serializes the creation, re-authentication
	/// and closing of the sessions of one browser, so the limit of 5 (BR-007)
	/// and the single session per account and browser (FR-047) hold under
	/// concurrency. A mutating use case takes it **first**.
	async fn lock_browser(&mut self, browser: &BrowserIdHash) -> Result<(), DomainError>;

	/// The session with that `sid`, closed or not (the domain decides).
	async fn find_by_id(&mut self, sid: &SessionId) -> Result<Option<Session>, DomainError>;

	/// The session with that cookie hash, closed or not.
	async fn find_by_cookie(
		&mut self,
		cookie: &SessionCookieHash,
	) -> Result<Option<Session>, DomainError>;

	/// Sessions of the browser that are not closed, oldest first; they may
	/// include expired ones that were not purged yet (the domain decides).
	async fn open_of_browser(
		&mut self,
		browser: &BrowserIdHash,
	) -> Result<Vec<Session>, DomainError>;

	/// Sessions of the account that are not closed, oldest first (account
	/// removal and password change close them all).
	async fn open_of_subject(&mut self, sub: &Subject) -> Result<Vec<Session>, DomainError>;

	/// Inserts or updates by `sid`. A repeated cookie hash is
	/// `DomainError::Conflict` with [`COOKIE_CONFLICT`]; a second open session
	/// of the account in the browser is `Conflict` with
	/// [`BROWSER_ACCOUNT_CONFLICT`]; a second open session in the same slot of
	/// the browser is `Conflict` with [`BROWSER_SLOT_CONFLICT`]. The slot of a
	/// stored session never changes; its browser changes only when the service
	/// assigns a new identifier to it (FR-110).
	async fn save(&mut self, session: &Session) -> Result<(), DomainError>;

	/// Deletes the session and its data (FR-051, BR-020). `true` if it existed.
	async fn delete(&mut self, sid: &SessionId) -> Result<bool, DomainError>;

	/// The sessions whose data must go away (FR-051, BR-020): the closed ones,
	/// which stay only until `authorization` acknowledged the notice of their
	/// closing (FR-052), and the open ones past their limit at `now`, whose
	/// closing with cause `expiration` and notice (FR-053) are still due. Never
	/// a valid open session. Oldest first, at most `limit`, read **for
	/// update**; a row another transaction holds is skipped, not waited for.
	async fn pending_removal(
		&mut self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<Session>, DomainError>;
}

#[async_trait]
pub trait KnownBrowserRepository: Send {
	async fn find(
		&mut self,
		sub: &Subject,
		browser: &BrowserIdHash,
	) -> Result<Option<KnownBrowser>, DomainError>;

	/// Inserts or updates by (`sub`, browser).
	async fn save(&mut self, known: &KnownBrowser) -> Result<(), DomainError>;

	/// Deletes at most `limit` browsers whose 90 days passed before `now`
	/// (section 12); returns how many.
	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError>;
}

/// Counters of failed attempts and blocks per (identifier, IP) pair (US-010).
/// The rule (10 failures in 5 minutes) lives in `LockoutPolicy`; this port
/// only stores and counts. Reads without mutation go through
/// `LockoutQueries` (CQRS-lite).
#[async_trait]
pub trait LoginAttemptRepository: Send {
	/// Advisory lock per pair: serializes the failures of one pair so two
	/// concurrent failures cannot both miss the tenth (BR-011). A mutating use
	/// case takes it first.
	async fn lock_pair(&mut self, key: &AttemptKey) -> Result<(), DomainError>;

	/// Records one failure of the pair at `at`.
	async fn add_failure(&mut self, key: &AttemptKey, at: Timestamp) -> Result<(), DomainError>;

	/// Failures of the pair recorded strictly after `since`.
	async fn count_failures_after(
		&mut self,
		key: &AttemptKey,
		since: Timestamp,
	) -> Result<usize, DomainError>;

	/// Deletes the failures of the pair recorded at or before `until` (they
	/// left the window); returns how many.
	async fn prune_failures(
		&mut self,
		key: &AttemptKey,
		until: Timestamp,
	) -> Result<u64, DomainError>;

	/// Blocks the pair until `until`. If it is already blocked the later end
	/// wins: a block is never shortened.
	async fn block(&mut self, key: &AttemptKey, until: Timestamp) -> Result<(), DomainError>;

	/// Housekeeping: deletes the failures that left the window and the blocks
	/// that ended, for all pairs, at most `limit` of each; returns how many
	/// rows went away.
	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError>;
}

/// Logins waiting for their second factor or their enrollment (US-004,
/// US-005). A row is consumed by the authentication it leads to.
#[async_trait]
pub trait PendingLoginRepository: Send {
	/// Inserts a new pending login.
	async fn save(&mut self, pending: &PendingLogin) -> Result<(), DomainError>;

	/// The pending login with that handle hash, read **for update** so two
	/// concurrent completions cannot both pass.
	async fn find(&mut self, hash: &PendingLoginHash) -> Result<Option<PendingLogin>, DomainError>;

	/// Deletes it. `true` if it existed: the one that gets `true` consumed it
	/// (a handle is single use).
	async fn delete(&mut self, hash: &PendingLoginHash) -> Result<bool, DomainError>;

	/// Deletes the ones of the account; with `until`, only what began at that
	/// instant or before.
	async fn delete_of_account(
		&mut self,
		sub: &Subject,
		until: Option<Timestamp>,
	) -> Result<(), DomainError>;

	/// Deletes at most `limit` whose lifetime elapsed by `now`; returns how
	/// many.
	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError>;
}

/// Password recoveries in progress (US-009). A row is consumed by the password
/// change it leads to.
#[async_trait]
pub trait RecoveryRepository: Send {
	/// Inserts or updates by handle hash.
	async fn save(&mut self, recovery: &PasswordRecovery) -> Result<(), DomainError>;

	/// The recovery with that handle hash, read **for update** so two
	/// concurrent requests cannot both pass.
	async fn find(&mut self, hash: &RecoveryHash) -> Result<Option<PasswordRecovery>, DomainError>;

	/// Deletes it. `true` if it existed: the one that gets `true` consumed it
	/// (a handle is single use).
	async fn delete(&mut self, hash: &RecoveryHash) -> Result<bool, DomainError>;

	/// Deletes at most `limit` whose lifetime elapsed by `now`; returns how
	/// many.
	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError>;
}

/// The live email code of an account and the log of its sends (BR-008,
/// BR-029). One live code per account: saving another replaces it (FR-031).
#[async_trait]
pub trait EmailCodeRepository: Send {
	/// Advisory lock per account: serializes sends and verifications so the
	/// limit of 3 sends and the 5 attempts hold under concurrency. A mutating
	/// use case takes it **first**.
	async fn lock_account(&mut self, sub: &Subject) -> Result<(), DomainError>;

	/// The live code of the account, if any (it may have expired: the domain
	/// decides).
	async fn find(&mut self, sub: &Subject) -> Result<Option<EmailCode>, DomainError>;

	/// Inserts or replaces the live code of the account.
	async fn save(&mut self, code: &EmailCode) -> Result<(), DomainError>;

	/// Deletes the live code (used, exhausted or expired). `true` if it existed.
	async fn delete(&mut self, sub: &Subject) -> Result<bool, DomainError>;

	/// Records one send to the account at `at`, whatever its purpose.
	async fn record_send(&mut self, sub: &Subject, at: Timestamp) -> Result<(), DomainError>;

	/// Sends to the account strictly after `since`, oldest first.
	async fn sends_after(
		&mut self,
		sub: &Subject,
		since: Timestamp,
	) -> Result<Vec<Timestamp>, DomainError>;

	/// Housekeeping: deletes the codes that expired or were exhausted and the
	/// sends that left the window, for every account, at most `limit` of each;
	/// returns how many rows went away.
	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError>;
}

/// Local audit trail of the context (US-013): what is written commits or
/// rolls back together with the fact that caused it. It only inserts: nothing
/// updates or deletes an event (NFR-010).
#[async_trait]
pub trait AuditRepository: Send {
	async fn append(&mut self, event: &AuthnAuditEvent) -> Result<(), DomainError>;
}
