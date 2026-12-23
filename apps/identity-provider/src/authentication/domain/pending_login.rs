//! A login that passed the password and waits for its second factor or for the
//! enrollment of one (US-004, US-005: FR-027, FR-028, BR-004).
//!
//! The SPEC does not describe this state (section 12 has no entity for it); it
//! is the minimum needed to carry the verified `sub` between steps without
//! creating a session first (provisional design, see the feature document):
//! an opaque handle of at least 128 random bits whose hash is the only thing
//! stored, bound to the pending request and to the browser, and short lived.
//! It is consumed by the authentication it leads to.

use super::browser::BrowserIdHash;
use super::lockout::IdentifierHash;
use super::opaque::{digest_type, secret_token};
use super::session_token::SessionId;
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

/// How long a pending login lives, in seconds. The SPEC gives no value; it
/// equals the lifetime of the pending request it belongs to (BR-026 of
/// `authorization`: 10 minutes), which it can never outlive anyway.
pub const PENDING_LOGIN_SECS: i64 = 600;

secret_token! {
	/// Value of the pending-login cookie (>= 128 random bits, NFR-005).
	PendingLoginHandle => PendingLoginHash
}

/// Handles compare by their hash (tests and the next-step value); the value is
/// never printed.
impl PartialEq for PendingLoginHandle {
	fn eq(&self, other: &Self) -> bool {
		self.hash().matches(&other.hash())
	}
}

impl Eq for PendingLoginHandle {}

digest_type! {
	/// Hash of a pending-login handle: the only form that is stored.
	PendingLoginHash
}

/// What the user must do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingStep {
	/// The account has a factor: ask for it (FR-027).
	SecondFactor,
	/// `mfa` was requested and the account has no factor: enroll one (FR-028).
	Enrollment,
}

impl PendingStep {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::SecondFactor => "second_factor",
			Self::Enrollment => "enrollment",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"second_factor" => Some(Self::SecondFactor),
			"enrollment" => Some(Self::Enrollment),
			_ => None,
		}
	}
}

/// Data to open a pending login after a correct password.
#[derive(Debug, Clone)]
pub struct NewPendingLogin {
	pub hash: PendingLoginHash,
	/// Identifier of the pending request of `authorization` (BR-019).
	pub request_id: String,
	pub sub: Subject,
	/// The (identifier, IP) pair of the password step: second-factor failures
	/// count against the same pair (FR-070, BR-011).
	pub identifier: IdentifierHash,
	pub browser: BrowserIdHash,
	pub remember: bool,
	/// The session the user chose to close because the browser holds 5
	/// (FR-050).
	pub close_session: Option<SessionId>,
	pub step: PendingStep,
	/// The `pwd` session that this second factor steps up to `mfa` (FR-092).
	/// Only valid with the step `SecondFactor` and without `close_session`.
	pub step_up: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLogin {
	hash: PendingLoginHash,
	request_id: String,
	sub: Subject,
	identifier: IdentifierHash,
	browser: BrowserIdHash,
	remember: bool,
	close_session: Option<SessionId>,
	step: PendingStep,
	step_up: Option<SessionId>,
	created_at: Timestamp,
}

impl PendingLogin {
	pub fn begin(new: NewPendingLogin, now: Timestamp) -> Self {
		Self {
			hash: new.hash,
			request_id: new.request_id,
			sub: new.sub,
			identifier: new.identifier,
			browser: new.browser,
			remember: new.remember,
			close_session: new.close_session,
			step: new.step,
			step_up: new.step_up,
			created_at: now,
		}
	}

	/// Rehydration from storage: the same data, with the stored creation
	/// instant.
	pub fn restore(new: NewPendingLogin, created_at: Timestamp) -> Self {
		Self::begin(new, created_at)
	}

	pub fn expires_at(&self) -> Timestamp {
		self.created_at.plus_secs(PENDING_LOGIN_SECS)
	}

	/// Valid until its lifetime has fully elapsed.
	pub fn is_valid_at(&self, now: Timestamp) -> bool {
		now.is_before(self.expires_at())
	}

	/// Does this pending login belong to that request and browser? Both must
	/// match: the handle alone, copied elsewhere, opens nothing.
	pub fn belongs_to(&self, request_id: &str, browser: &BrowserIdHash) -> bool {
		self.request_id == request_id && self.browser.matches(browser)
	}

	pub fn hash(&self) -> &PendingLoginHash {
		&self.hash
	}

	pub fn request_id(&self) -> &str {
		&self.request_id
	}

	pub fn sub(&self) -> &Subject {
		&self.sub
	}

	pub fn identifier(&self) -> &IdentifierHash {
		&self.identifier
	}

	pub fn browser(&self) -> &BrowserIdHash {
		&self.browser
	}

	pub fn remember(&self) -> bool {
		self.remember
	}

	pub fn close_session(&self) -> Option<&SessionId> {
		self.close_session.as_ref()
	}

	pub fn step(&self) -> PendingStep {
		self.step
	}

	/// The session to step up to `mfa` instead of opening one (FR-092).
	pub fn step_up(&self) -> Option<&SessionId> {
		self.step_up.as_ref()
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::domain::BrowserId;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(1_797_242_400 + offset)
	}

	fn pending(step: PendingStep) -> (PendingLogin, PendingLoginHandle, BrowserId) {
		let handle = PendingLoginHandle::generate().unwrap();
		let browser = BrowserId::generate().unwrap();
		let pending = PendingLogin::begin(
			NewPendingLogin {
				hash: handle.hash(),
				request_id: "req-1".to_owned(),
				sub: Subject::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10").unwrap(),
				identifier: IdentifierHash::of("ana@yimall.co"),
				browser: browser.hash(),
				remember: true,
				close_session: None,
				step,
				step_up: None,
			},
			at(0),
		);
		(pending, handle, browser)
	}

	#[test]
	fn a_pending_login_lives_ten_minutes() {
		let (pending, ..) = pending(PendingStep::SecondFactor);
		assert!(pending.is_valid_at(at(0)));
		assert!(pending.is_valid_at(at(PENDING_LOGIN_SECS - 1)));
		assert!(!pending.is_valid_at(at(PENDING_LOGIN_SECS)));
		assert!(!pending.is_valid_at(at(PENDING_LOGIN_SECS + 1)));
	}

	#[test]
	fn it_belongs_only_to_its_request_and_browser() {
		let (pending, _, browser) = pending(PendingStep::Enrollment);
		assert!(pending.belongs_to("req-1", &browser.hash()));
		assert!(!pending.belongs_to("req-2", &browser.hash()));
		let other = BrowserId::generate().unwrap();
		assert!(!pending.belongs_to("req-1", &other.hash()));
	}

	#[test]
	fn the_step_round_trips_and_the_handle_is_redacted() {
		for step in [PendingStep::SecondFactor, PendingStep::Enrollment] {
			assert_eq!(PendingStep::parse(step.as_str()), Some(step));
		}
		assert_eq!(PendingStep::parse("other"), None);
		let (pending, handle, _) = pending(PendingStep::SecondFactor);
		assert_eq!(pending.hash(), &handle.hash());
		assert!(!format!("{handle:?}{pending:?}").contains(handle.expose()));
	}
}
