//! The `Session` aggregate: the session of a user in the Identity Provider
//! (glossary, section 12, FR-046 to FR-049, FR-051, FR-053, BR-005 to BR-007,
//! BR-025).
//!
//! Business operations (`create`, `touch`, `reauthenticate`, `step_up`,
//! `close`, `expire`) enforce the invariants; [`Session::restore`] only rehydrates a
//! stored session after checking its structural consistency, without applying
//! lifetime policy (a stored session may legitimately be expired).

use thiserror::Error;

use super::acr::Acr;
use super::browser::BrowserIdHash;
use super::policy::SessionPolicy;
use super::request_context::RequestContext;
use super::session_token::{SessionCookieHash, SessionId};
use super::slot::SessionSlot;
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

/// Why a session ended. Only the causes the SPEC documents: FR-052 (logout,
/// account removal, password recovery, password change) and FR-053
/// (expiration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloseCause {
	/// The user (or `authorization`) logged out (FR-056).
	Logout,
	/// The account was deactivated, is being deleted or was deleted (FR-058).
	AccountRemoval,
	/// Password recovery completed (FR-067).
	PasswordRecovery,
	/// The password was changed from the account pages (FR-101).
	PasswordChange,
	/// The idle or absolute limit passed (FR-053).
	Expiration,
}

impl CloseCause {
	pub const ALL: [Self; 5] = [
		Self::Logout,
		Self::AccountRemoval,
		Self::PasswordRecovery,
		Self::PasswordChange,
		Self::Expiration,
	];

	/// Stable literal for storage and for the notice to `authorization`.
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Logout => "logout",
			Self::AccountRemoval => "account_removal",
			Self::PasswordRecovery => "password_recovery",
			Self::PasswordChange => "password_change",
			Self::Expiration => "expiration",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|cause| cause.as_str() == raw)
	}
}

/// A session operation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SessionError {
	/// The session is closed.
	#[error("the session is closed")]
	Closed,
	/// The session passed its idle or absolute limit.
	#[error("the session is expired")]
	Expired,
	/// `expire` was asked for a session that has not reached its limit.
	#[error("the session has not expired yet")]
	NotExpired,
	/// A re-authentication or a step-up must rotate the cookie value (FR-047,
	/// FR-092).
	#[error("the cookie value must change on re-authentication")]
	CookieNotRotated,
	/// A step-up was asked for a session that already has `acr` `mfa`. The SPEC
	/// only describes the step-up of a `pwd` session (FR-092), so this is
	/// refused (doubt of T-03b).
	#[error("the session already has acr mfa")]
	AlreadyMfa,
	/// A stored session is internally inconsistent.
	#[error("the stored session is inconsistent")]
	Inconsistent,
}

/// Data to open a session after a complete authentication (FR-046).
#[derive(Debug, Clone)]
pub struct NewSession {
	pub sid: SessionId,
	pub cookie_hash: SessionCookieHash,
	pub sub: Subject,
	pub acr: Acr,
	pub browser: BrowserIdHash,
	/// Free slot of the browser the session takes (BR-007).
	pub slot: SessionSlot,
	pub remember: bool,
	pub context: RequestContext,
}

/// Data of a re-authentication in the same browser (FR-047).
#[derive(Debug, Clone)]
pub struct Reauthentication {
	/// Hash of the new cookie value.
	pub cookie_hash: SessionCookieHash,
	pub acr: Acr,
	pub remember: bool,
	pub context: RequestContext,
}

/// A stored session as read from persistence.
#[derive(Debug, Clone)]
pub struct RestoredSession {
	pub sid: SessionId,
	pub cookie_hash: SessionCookieHash,
	pub sub: Subject,
	pub auth_time: Timestamp,
	pub acr: Acr,
	pub browser: BrowserIdHash,
	pub slot: SessionSlot,
	pub remember: bool,
	pub created_at: Timestamp,
	pub last_seen_at: Timestamp,
	pub context: RequestContext,
	pub closed: Option<(Timestamp, CloseCause)>,
}

#[derive(Debug, Clone)]
pub struct Session {
	sid: SessionId,
	cookie_hash: SessionCookieHash,
	sub: Subject,
	auth_time: Timestamp,
	acr: Acr,
	browser: BrowserIdHash,
	slot: SessionSlot,
	remember: bool,
	created_at: Timestamp,
	last_seen_at: Timestamp,
	context: RequestContext,
	closed: Option<(Timestamp, CloseCause)>,
}

impl Session {
	/// Business constructor: a complete authentication at `now` (FR-046).
	pub fn create(new: NewSession, now: Timestamp) -> Self {
		Self {
			sid: new.sid,
			cookie_hash: new.cookie_hash,
			sub: new.sub,
			auth_time: now,
			acr: new.acr,
			browser: new.browser,
			slot: new.slot,
			remember: new.remember,
			created_at: now,
			last_seen_at: now,
			context: new.context,
			closed: None,
		}
	}

	/// Rehydration from storage. Checks only structural consistency: instants
	/// in order. It never applies the lifetime policy.
	pub fn restore(stored: RestoredSession) -> Result<Self, SessionError> {
		let ordered = !stored.last_seen_at.is_before(stored.created_at)
			&& !stored.auth_time.is_before(stored.created_at)
			&& stored
				.closed
				.is_none_or(|(at, _)| !at.is_before(stored.created_at));
		if !ordered {
			return Err(SessionError::Inconsistent);
		}
		Ok(Self {
			sid: stored.sid,
			cookie_hash: stored.cookie_hash,
			sub: stored.sub,
			auth_time: stored.auth_time,
			acr: stored.acr,
			browser: stored.browser,
			slot: stored.slot,
			remember: stored.remember,
			created_at: stored.created_at,
			last_seen_at: stored.last_seen_at,
			context: stored.context,
			closed: stored.closed,
		})
	}

	fn policy(&self) -> SessionPolicy {
		SessionPolicy::for_remember(self.remember)
	}

	/// Has the idle or absolute limit passed at `now`? Independent of closing.
	pub fn is_expired_at(&self, now: Timestamp) -> bool {
		self.policy()
			.is_expired(self.created_at, self.last_seen_at, now)
	}

	/// A valid session is not closed and not expired (glossary). The account
	/// being active is checked by the use case against `identity-and-accounts`.
	pub fn is_valid_at(&self, now: Timestamp) -> bool {
		self.closed.is_none() && !self.is_expired_at(now)
	}

	fn ensure_valid(&self, now: Timestamp) -> Result<(), SessionError> {
		if self.closed.is_some() {
			return Err(SessionError::Closed);
		}
		if self.is_expired_at(now) {
			return Err(SessionError::Expired);
		}
		Ok(())
	}

	/// The session is used to authenticate a request (SSO): the idle limit
	/// restarts. The clock never moves the last use backwards.
	pub fn touch(&mut self, now: Timestamp) -> Result<(), SessionError> {
		self.ensure_valid(now)?;
		if now.is_after(self.last_seen_at) {
			self.last_seen_at = now;
		}
		Ok(())
	}

	/// The same account authenticates again in the same browser (FR-047,
	/// BR-025): the `sid` and the creation instant are kept; `auth_time`,
	/// `acr` and `amr` are updated and the cookie value rotates. Only a valid
	/// session can be re-authenticated; otherwise a new session is created.
	pub fn reauthenticate(
		&mut self,
		change: Reauthentication,
		now: Timestamp,
	) -> Result<(), SessionError> {
		self.ensure_valid(now)?;
		if change.cookie_hash.matches(&self.cookie_hash) {
			return Err(SessionError::CookieNotRotated);
		}
		self.cookie_hash = change.cookie_hash;
		self.auth_time = now;
		self.acr = change.acr;
		self.remember = change.remember;
		self.context = change.context;
		if now.is_after(self.last_seen_at) {
			self.last_seen_at = now;
		}
		Ok(())
	}

	/// Step-up of a `pwd` session to `mfa` once the user verified a second
	/// factor (FR-092, BR-005, BR-029): `acr` becomes `mfa` (`amr` follows),
	/// the cookie value rotates and the use restarts the idle limit. The `sid`,
	/// the slot, the creation instant, `auth_time` and «remember me» do not
	/// change. Only a valid session with `acr` `pwd` can be stepped up.
	pub fn step_up(
		&mut self,
		cookie_hash: SessionCookieHash,
		now: Timestamp,
	) -> Result<(), SessionError> {
		self.ensure_valid(now)?;
		if self.acr == Acr::Mfa {
			return Err(SessionError::AlreadyMfa);
		}
		if cookie_hash.matches(&self.cookie_hash) {
			return Err(SessionError::CookieNotRotated);
		}
		self.cookie_hash = cookie_hash;
		self.acr = Acr::Mfa;
		if now.is_after(self.last_seen_at) {
			self.last_seen_at = now;
		}
		Ok(())
	}

	/// The service assigned a new identifier to the browser that holds this
	/// session (FR-110). Only the browser changes: the `sid`, the slot, the
	/// cookie and every instant stay, and this is not a use of the session.
	/// Only a valid session moves.
	pub fn reassign_browser(
		&mut self,
		browser: BrowserIdHash,
		now: Timestamp,
	) -> Result<(), SessionError> {
		self.ensure_valid(now)?;
		self.browser = browser;
		Ok(())
	}

	/// Closes the session with its cause (FR-052). A closed session cannot be
	/// closed again: idempotence is the use case's concern (FR-103).
	pub fn close(&mut self, cause: CloseCause, now: Timestamp) -> Result<(), SessionError> {
		if self.closed.is_some() {
			return Err(SessionError::Closed);
		}
		self.closed = Some((now, cause));
		Ok(())
	}

	/// Closes an expired session with cause `expiration` (FR-053).
	pub fn expire(&mut self, now: Timestamp) -> Result<(), SessionError> {
		if self.closed.is_some() {
			return Err(SessionError::Closed);
		}
		if !self.is_expired_at(now) {
			return Err(SessionError::NotExpired);
		}
		self.closed = Some((now, CloseCause::Expiration));
		Ok(())
	}

	/// When the session stops being valid: the earlier of the idle and the
	/// absolute limit.
	pub fn expires_at(&self) -> Timestamp {
		self.policy().deadline(self.created_at, self.last_seen_at)
	}

	pub fn sid(&self) -> &SessionId {
		&self.sid
	}

	pub fn cookie_hash(&self) -> &SessionCookieHash {
		&self.cookie_hash
	}

	pub fn sub(&self) -> &Subject {
		&self.sub
	}

	pub fn auth_time(&self) -> Timestamp {
		self.auth_time
	}

	pub fn acr(&self) -> Acr {
		self.acr
	}

	pub fn browser(&self) -> &BrowserIdHash {
		&self.browser
	}

	/// The slot of the browser the session lives in; it never changes.
	pub fn slot(&self) -> SessionSlot {
		self.slot
	}

	pub fn remember(&self) -> bool {
		self.remember
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}

	pub fn last_seen_at(&self) -> Timestamp {
		self.last_seen_at
	}

	pub fn context(&self) -> &RequestContext {
		&self.context
	}

	pub fn closed(&self) -> Option<(Timestamp, CloseCause)> {
		self.closed
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::domain::browser::BrowserId;
	use crate::authentication::domain::request_context::SourceIp;
	use crate::authentication::domain::session_token::SessionCookie;
	use crate::authentication::domain::slot::SlotCookie;

	const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
	const T0: i64 = 1_796_896_800;
	const MIN: i64 = 60;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + offset)
	}

	fn new_session(remember: bool, acr: Acr) -> NewSession {
		NewSession {
			sid: SessionId::generate().unwrap(),
			cookie_hash: SessionCookie::generate().unwrap().hash(),
			sub: Subject::restore(SUB).unwrap(),
			acr,
			browser: BrowserId::generate().unwrap().hash(),
			slot: SessionSlot::new(2).unwrap(),
			remember,
			context: RequestContext::none()
				.with_ip(SourceIp::new("203.0.113.7".parse().unwrap()))
				.with_user_agent("curl/8"),
		}
	}

	fn reauth(acr: Acr, remember: bool) -> Reauthentication {
		Reauthentication {
			cookie_hash: SessionCookie::generate().unwrap().hash(),
			acr,
			remember,
			context: RequestContext::none(),
		}
	}

	// FR-046
	#[test]
	fn a_new_session_starts_valid_with_auth_time_equal_to_creation() {
		let session = Session::create(new_session(false, Acr::Pwd), at(0));
		assert!(session.is_valid_at(at(0)));
		assert_eq!(session.auth_time(), at(0));
		assert_eq!(session.created_at(), at(0));
		assert_eq!(session.last_seen_at(), at(0));
		assert_eq!(session.acr().amr_values(), ["pwd"]);
		assert!(session.closed().is_none());
		assert_eq!(session.expires_at(), at(30 * MIN));
	}

	// FR-048, US-006
	#[test]
	fn a_standard_session_expires_after_30_idle_minutes() {
		let session = Session::create(new_session(false, Acr::Pwd), at(0));
		assert!(session.is_valid_at(at(30 * MIN)));
		assert!(!session.is_valid_at(at(30 * MIN + 1)));
		assert!(session.is_expired_at(at(30 * MIN + 1)));
	}

	// FR-049
	#[test]
	fn a_remembered_session_expires_after_7_idle_days() {
		let session = Session::create(new_session(true, Acr::Mfa), at(0));
		assert!(session.is_valid_at(at(7 * 86_400)));
		assert!(!session.is_valid_at(at(7 * 86_400 + 1)));
	}

	// glossary: using the session restarts the idle limit; the absolute one stays
	#[test]
	fn using_the_session_restarts_the_idle_limit_but_not_the_absolute_one() {
		let mut session = Session::create(new_session(false, Acr::Pwd), at(0));
		for minute in [25, 50, 75] {
			session.touch(at(minute * MIN)).unwrap();
		}
		assert_eq!(session.last_seen_at(), at(75 * MIN));
		assert!(session.is_valid_at(at(105 * MIN)));
		// 12 hours after creation it is expired even if just used
		let mut busy = Session::create(new_session(false, Acr::Pwd), at(0));
		let mut now = 0;
		while now < 12 * 3_600 {
			now += 20 * MIN;
			busy.touch(at(now.min(12 * 3_600))).unwrap();
		}
		assert!(!busy.is_valid_at(at(12 * 3_600 + 1)));
		assert_eq!(busy.touch(at(12 * 3_600 + 1)), Err(SessionError::Expired));
	}

	#[test]
	fn the_clock_never_moves_the_last_use_backwards() {
		let mut session = Session::create(new_session(false, Acr::Pwd), at(100));
		session.touch(at(50)).unwrap();
		assert_eq!(session.last_seen_at(), at(100));
	}

	#[test]
	fn an_expired_or_closed_session_cannot_be_used() {
		let mut expired = Session::create(new_session(false, Acr::Pwd), at(0));
		assert_eq!(expired.touch(at(31 * MIN)), Err(SessionError::Expired));
		assert_eq!(expired.last_seen_at(), at(0));
		let mut closed = Session::create(new_session(false, Acr::Pwd), at(0));
		closed.close(CloseCause::Logout, at(MIN)).unwrap();
		assert_eq!(closed.touch(at(2 * MIN)), Err(SessionError::Closed));
		assert!(!closed.is_valid_at(at(2 * MIN)));
	}

	// FR-047, BR-025, US-006
	#[test]
	fn reauthenticating_keeps_the_sid_updates_the_authentication_and_rotates_the_cookie() {
		let mut session = Session::create(new_session(false, Acr::Pwd), at(0));
		let sid = session.sid().clone();
		let created = session.created_at();
		let old_cookie = session.cookie_hash().clone();
		let change = reauth(Acr::Mfa, true);
		let new_cookie = change.cookie_hash.clone();
		session.reauthenticate(change, at(20 * MIN)).unwrap();
		assert_eq!(session.sid(), &sid);
		assert_eq!(session.created_at(), created);
		assert_eq!(session.auth_time(), at(20 * MIN));
		assert_eq!(session.last_seen_at(), at(20 * MIN));
		assert_eq!(session.acr(), Acr::Mfa);
		assert_eq!(session.acr().amr_values(), ["pwd", "otp", "mfa"]);
		assert!(session.remember());
		assert_eq!(session.cookie_hash(), &new_cookie);
		assert_ne!(session.cookie_hash(), &old_cookie);
		// decision 12: the slot of the session never changes
		assert_eq!(session.slot(), SessionSlot::new(2).unwrap());
	}

	// decision 12: a cookie opens a session only in its own slot
	#[test]
	fn a_slot_cookie_opens_the_session_only_with_its_slot_and_hash() {
		let session = Session::create(new_session(false, Acr::Pwd), at(0));
		let right = SlotCookie::new(session.slot(), session.cookie_hash().clone());
		assert!(right.opens(&session));
		let other_slot =
			SlotCookie::new(SessionSlot::new(3).unwrap(), session.cookie_hash().clone());
		assert!(!other_slot.opens(&session));
		let other_hash = SlotCookie::new(session.slot(), SessionCookie::generate().unwrap().hash());
		assert!(!other_hash.opens(&session));
	}

	// FR-092, BR-005, BR-029
	#[test]
	fn a_step_up_raises_acr_and_rotates_the_cookie_without_touching_auth_time() {
		let mut session = Session::create(new_session(true, Acr::Pwd), at(0));
		let sid = session.sid().clone();
		let old_cookie = session.cookie_hash().clone();
		let fresh = SessionCookie::generate().unwrap().hash();
		session.step_up(fresh.clone(), at(20 * MIN)).unwrap();
		assert_eq!(session.acr(), Acr::Mfa);
		assert_eq!(session.acr().amr_values(), ["pwd", "otp", "mfa"]);
		assert_eq!(session.auth_time(), at(0), "auth_time does not change");
		assert_eq!(session.created_at(), at(0));
		assert_eq!(session.sid(), &sid);
		assert_eq!(session.slot(), SessionSlot::new(2).unwrap());
		assert!(session.remember());
		assert_eq!(session.cookie_hash(), &fresh);
		assert_ne!(session.cookie_hash(), &old_cookie);
		assert_eq!(session.last_seen_at(), at(20 * MIN));
		let old = SlotCookie::new(session.slot(), old_cookie);
		assert!(!old.opens(&session), "the old cookie opens nothing");
	}

	#[test]
	fn a_step_up_needs_a_valid_pwd_session_and_a_new_cookie() {
		let mut expired = Session::create(new_session(false, Acr::Pwd), at(0));
		let fresh = SessionCookie::generate().unwrap().hash();
		assert_eq!(
			expired.step_up(fresh.clone(), at(31 * MIN)),
			Err(SessionError::Expired)
		);
		assert_eq!(expired.acr(), Acr::Pwd);
		let mut closed = Session::create(new_session(false, Acr::Pwd), at(0));
		closed.close(CloseCause::Logout, at(MIN)).unwrap();
		assert_eq!(
			closed.step_up(fresh.clone(), at(2 * MIN)),
			Err(SessionError::Closed)
		);
		assert_eq!(closed.acr(), Acr::Pwd);
		let mut mfa = Session::create(new_session(false, Acr::Mfa), at(0));
		assert_eq!(mfa.step_up(fresh, at(MIN)), Err(SessionError::AlreadyMfa));
		let mut pwd = Session::create(new_session(false, Acr::Pwd), at(0));
		let same = pwd.cookie_hash().clone();
		assert_eq!(
			pwd.step_up(same, at(MIN)),
			Err(SessionError::CookieNotRotated)
		);
		assert_eq!(pwd.acr(), Acr::Pwd);
	}

	#[test]
	fn reauthenticating_with_the_same_cookie_is_refused() {
		let mut session = Session::create(new_session(false, Acr::Pwd), at(0));
		let same = Reauthentication {
			cookie_hash: session.cookie_hash().clone(),
			acr: Acr::Pwd,
			remember: false,
			context: RequestContext::none(),
		};
		assert_eq!(
			session.reauthenticate(same, at(MIN)),
			Err(SessionError::CookieNotRotated)
		);
		assert_eq!(session.auth_time(), at(0));
	}

	#[test]
	fn only_a_valid_session_can_be_reauthenticated() {
		let mut expired = Session::create(new_session(false, Acr::Pwd), at(0));
		assert_eq!(
			expired.reauthenticate(reauth(Acr::Pwd, false), at(31 * MIN)),
			Err(SessionError::Expired)
		);
		let mut closed = Session::create(new_session(false, Acr::Pwd), at(0));
		closed.close(CloseCause::Logout, at(MIN)).unwrap();
		assert_eq!(
			closed.reauthenticate(reauth(Acr::Pwd, false), at(2 * MIN)),
			Err(SessionError::Closed)
		);
	}

	// FR-052: every documented cause, once
	#[test]
	fn a_session_closes_once_with_its_cause() {
		for cause in CloseCause::ALL {
			let mut session = Session::create(new_session(false, Acr::Pwd), at(0));
			session.close(cause, at(MIN)).unwrap();
			assert_eq!(session.closed(), Some((at(MIN), cause)));
			assert_eq!(
				session.close(CloseCause::Logout, at(2 * MIN)),
				Err(SessionError::Closed)
			);
			assert_eq!(session.closed(), Some((at(MIN), cause)));
		}
	}

	#[test]
	fn the_close_causes_are_the_documented_ones_with_stable_literals() {
		let literals: Vec<_> = CloseCause::ALL.iter().map(|c| c.as_str()).collect();
		assert_eq!(
			literals,
			[
				"logout",
				"account_removal",
				"password_recovery",
				"password_change",
				"expiration"
			]
		);
		for cause in CloseCause::ALL {
			assert_eq!(CloseCause::parse(cause.as_str()), Some(cause));
		}
		assert_eq!(CloseCause::parse("other"), None);
	}

	// FR-053
	#[test]
	fn expire_closes_with_cause_expiration_only_when_the_limit_passed() {
		let mut session = Session::create(new_session(false, Acr::Pwd), at(0));
		assert_eq!(session.expire(at(30 * MIN)), Err(SessionError::NotExpired));
		assert!(session.closed().is_none());
		session.expire(at(31 * MIN)).unwrap();
		assert_eq!(
			session.closed(),
			Some((at(31 * MIN), CloseCause::Expiration))
		);
		assert_eq!(session.expire(at(32 * MIN)), Err(SessionError::Closed));
	}

	// FR-110
	#[test]
	fn a_new_browser_identifier_moves_only_a_valid_session_and_changes_nothing_else() {
		let mut session = Session::create(new_session(true, Acr::Mfa), at(0));
		let before = session.clone();
		let to = BrowserId::generate().unwrap().hash();
		session.reassign_browser(to.clone(), at(MIN)).unwrap();
		assert_eq!(session.browser(), &to);
		assert_eq!(session.sid(), before.sid());
		assert_eq!(session.slot(), before.slot());
		assert_eq!(session.cookie_hash(), before.cookie_hash());
		assert_eq!(session.created_at(), before.created_at());
		assert_eq!(session.auth_time(), before.auth_time());
		assert_eq!(session.last_seen_at(), before.last_seen_at());

		let other = BrowserId::generate().unwrap().hash();
		assert_eq!(
			session.reassign_browser(other.clone(), at(8 * 86_400)),
			Err(SessionError::Expired)
		);
		session.close(CloseCause::Logout, at(2 * MIN)).unwrap();
		assert_eq!(
			session.reassign_browser(other, at(3 * MIN)),
			Err(SessionError::Closed)
		);
		assert_eq!(session.browser(), &to);
	}

	fn restored(session: &Session) -> RestoredSession {
		RestoredSession {
			sid: session.sid().clone(),
			cookie_hash: session.cookie_hash().clone(),
			sub: session.sub().clone(),
			auth_time: session.auth_time(),
			acr: session.acr(),
			browser: session.browser().clone(),
			slot: session.slot(),
			remember: session.remember(),
			created_at: session.created_at(),
			last_seen_at: session.last_seen_at(),
			context: session.context().clone(),
			closed: session.closed(),
		}
	}

	#[test]
	fn restore_keeps_every_field_and_does_not_apply_the_lifetime_policy() {
		let mut original = Session::create(new_session(true, Acr::Mfa), at(0));
		original.close(CloseCause::PasswordChange, at(MIN)).unwrap();
		let back = Session::restore(restored(&original)).unwrap();
		assert_eq!(back.sid(), original.sid());
		assert_eq!(back.closed(), original.closed());
		assert_eq!(back.context(), original.context());
		assert_eq!(back.slot(), original.slot());
		// a stored session far past its limit still restores
		let old = Session::create(new_session(false, Acr::Pwd), at(0));
		let back = Session::restore(restored(&old)).unwrap();
		assert!(!back.is_valid_at(at(10 * 86_400)));
	}

	#[test]
	fn restore_rejects_instants_out_of_order() {
		let session = Session::create(new_session(false, Acr::Pwd), at(100));
		let mut before_creation = restored(&session);
		before_creation.last_seen_at = at(99);
		let mut auth_before = restored(&session);
		auth_before.auth_time = at(99);
		let mut closed_before = restored(&session);
		closed_before.closed = Some((at(99), CloseCause::Logout));
		for bad in [before_creation, auth_before, closed_before] {
			assert_eq!(
				Session::restore(bad).err(),
				Some(SessionError::Inconsistent)
			);
		}
	}

	// NFR-007
	#[test]
	fn debug_of_a_session_does_not_leak_the_cookie_hash_or_the_user_agent() {
		let session = Session::create(new_session(false, Acr::Pwd), at(0));
		let shown = format!("{session:?}");
		assert!(!shown.contains(session.cookie_hash().as_str()), "{shown}");
		assert!(!shown.contains("curl"), "{shown}");
	}
}
