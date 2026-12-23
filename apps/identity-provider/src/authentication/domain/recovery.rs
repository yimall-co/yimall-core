//! A password recovery in progress (US-009: FR-059 to FR-069, BR-013).
//!
//! The SPEC describes no entity for it (section 12): it is the minimum that
//! carries the verified `sub` between the steps after the recovery code was
//! accepted (provisional design, see the feature document). Like the pending
//! login, it is an opaque handle of at least 128 random bits whose hash is the
//! only thing stored, bound to the pending request and to the browser, short
//! lived and single use. The handle is only issued **after** the code of the
//! recovery was verified, so an unknown account and an eligible one cannot be
//! told apart before that point (FR-059).

use super::browser::BrowserIdHash;
use super::lockout::IdentifierHash;
use super::opaque::{digest_type, secret_token};
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

/// How long a recovery in progress lives, in seconds. The SPEC gives no value:
/// it equals the lifetime of a pending login and of the email code (10 min).
pub const RECOVERY_SECS: i64 = 600;

secret_token! {
	/// Value of the recovery cookie (>= 128 random bits, NFR-005).
	RecoveryHandle => RecoveryHash
}

/// Handles compare by their hash; the value is never printed.
impl PartialEq for RecoveryHandle {
	fn eq(&self, other: &Self) -> bool {
		self.hash().matches(&other.hash())
	}
}

impl Eq for RecoveryHandle {}

digest_type! {
	/// Hash of a recovery handle: the only form that is stored.
	RecoveryHash
}

/// Where the recovery stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryStage {
	/// The recovery code was right and the account has a factor: its second
	/// factor is asked (FR-060).
	SecondFactor,
	/// The user is verified: the new password is asked (FR-061).
	NewPassword,
	/// A new password is being set: another request with the same handle must
	/// not set one too. It goes back to `NewPassword` if the change is refused.
	Applying,
}

impl RecoveryStage {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::SecondFactor => "second_factor",
			Self::NewPassword => "new_password",
			Self::Applying => "applying",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"second_factor" => Some(Self::SecondFactor),
			"new_password" => Some(Self::NewPassword),
			"applying" => Some(Self::Applying),
			_ => None,
		}
	}
}

/// A transition the stage does not allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTransition;

/// Data to open a recovery in progress after a correct recovery code.
#[derive(Debug, Clone)]
pub struct NewRecovery {
	pub hash: RecoveryHash,
	/// Identifier of the pending request of `authorization` (BR-019).
	pub request_id: String,
	pub sub: Subject,
	/// The (identifier, IP) pair of the recovery: failed codes count against it
	/// (FR-070, BR-011).
	pub identifier: IdentifierHash,
	pub browser: BrowserIdHash,
	pub stage: RecoveryStage,
	/// The second factor was verified (BR-029: the `acr` reflects it).
	pub second_factor_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordRecovery {
	hash: RecoveryHash,
	request_id: String,
	sub: Subject,
	identifier: IdentifierHash,
	browser: BrowserIdHash,
	stage: RecoveryStage,
	second_factor_verified: bool,
	created_at: Timestamp,
}

impl PasswordRecovery {
	/// Opens a recovery: the account with a factor must verify it before the
	/// password, so the stage is decided by the caller from the factors.
	pub fn begin(new: NewRecovery, now: Timestamp) -> Self {
		Self::restore(new, now)
	}

	/// Rehydration from storage: the same data, with the stored creation
	/// instant.
	pub fn restore(new: NewRecovery, created_at: Timestamp) -> Self {
		Self {
			hash: new.hash,
			request_id: new.request_id,
			sub: new.sub,
			identifier: new.identifier,
			browser: new.browser,
			stage: new.stage,
			second_factor_verified: new.second_factor_verified,
			created_at,
		}
	}

	pub fn expires_at(&self) -> Timestamp {
		self.created_at.plus_secs(RECOVERY_SECS)
	}

	/// Valid until its lifetime has fully elapsed.
	pub fn is_valid_at(&self, now: Timestamp) -> bool {
		now.is_before(self.expires_at())
	}

	/// Does it belong to that request and browser? Both must match: the handle
	/// alone, copied elsewhere, opens nothing.
	pub fn belongs_to(&self, request_id: &str, browser: &BrowserIdHash) -> bool {
		self.request_id == request_id && self.browser.matches(browser)
	}

	/// FR-060: the second factor was verified; the password comes next.
	pub fn second_factor_verified(&mut self) -> Result<(), InvalidTransition> {
		if self.stage != RecoveryStage::SecondFactor {
			return Err(InvalidTransition);
		}
		self.stage = RecoveryStage::NewPassword;
		self.second_factor_verified = true;
		Ok(())
	}

	/// A new password is being set; nobody else may set one meanwhile.
	pub fn start_applying(&mut self) -> Result<(), InvalidTransition> {
		if self.stage != RecoveryStage::NewPassword {
			return Err(InvalidTransition);
		}
		self.stage = RecoveryStage::Applying;
		Ok(())
	}

	/// The new password was refused: the user may try another.
	pub fn stop_applying(&mut self) -> Result<(), InvalidTransition> {
		if self.stage != RecoveryStage::Applying {
			return Err(InvalidTransition);
		}
		self.stage = RecoveryStage::NewPassword;
		Ok(())
	}

	pub fn hash(&self) -> &RecoveryHash {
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

	pub fn stage(&self) -> RecoveryStage {
		self.stage
	}

	pub fn has_verified_second_factor(&self) -> bool {
		self.second_factor_verified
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

	fn recovery(stage: RecoveryStage) -> (PasswordRecovery, RecoveryHandle, BrowserId) {
		let handle = RecoveryHandle::generate().unwrap();
		let browser = BrowserId::generate().unwrap();
		let recovery = PasswordRecovery::begin(
			NewRecovery {
				hash: handle.hash(),
				request_id: "req-1".to_owned(),
				sub: Subject::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10").unwrap(),
				identifier: IdentifierHash::of("ana@yimall.co"),
				browser: browser.hash(),
				stage,
				second_factor_verified: false,
			},
			at(0),
		);
		(recovery, handle, browser)
	}

	#[test]
	fn a_recovery_lives_ten_minutes() {
		let (recovery, ..) = recovery(RecoveryStage::NewPassword);
		assert!(recovery.is_valid_at(at(0)));
		assert!(recovery.is_valid_at(at(RECOVERY_SECS - 1)));
		assert!(!recovery.is_valid_at(at(RECOVERY_SECS)));
	}

	#[test]
	fn it_belongs_only_to_its_request_and_browser() {
		let (recovery, _, browser) = recovery(RecoveryStage::NewPassword);
		assert!(recovery.belongs_to("req-1", &browser.hash()));
		assert!(!recovery.belongs_to("req-2", &browser.hash()));
		let other = BrowserId::generate().unwrap();
		assert!(!recovery.belongs_to("req-1", &other.hash()));
	}

	#[test]
	fn the_stages_only_move_forward_or_back_from_applying() {
		let (mut second, ..) = recovery(RecoveryStage::SecondFactor);
		assert_eq!(second.start_applying(), Err(InvalidTransition));
		assert_eq!(second.stop_applying(), Err(InvalidTransition));
		assert!(!second.has_verified_second_factor());
		second.second_factor_verified().unwrap();
		assert_eq!(second.stage(), RecoveryStage::NewPassword);
		assert!(second.has_verified_second_factor());
		assert_eq!(second.second_factor_verified(), Err(InvalidTransition));
		second.start_applying().unwrap();
		assert_eq!(second.start_applying(), Err(InvalidTransition));
		second.stop_applying().unwrap();
		assert_eq!(second.stage(), RecoveryStage::NewPassword);
	}

	#[test]
	fn the_stage_round_trips_and_the_handle_is_redacted() {
		for stage in [
			RecoveryStage::SecondFactor,
			RecoveryStage::NewPassword,
			RecoveryStage::Applying,
		] {
			assert_eq!(RecoveryStage::parse(stage.as_str()), Some(stage));
		}
		assert_eq!(RecoveryStage::parse("other"), None);
		let (recovery, handle, _) = recovery(RecoveryStage::NewPassword);
		assert_eq!(recovery.hash(), &handle.hash());
		assert!(!format!("{handle:?}{recovery:?}").contains(handle.expose()));
	}
}
