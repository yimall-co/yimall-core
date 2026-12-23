//! One-time code sent by email (BR-008, BR-029, FR-030 to FR-034, section 12):
//! 6 digits, valid 10 minutes, single use, invalidated after 5 failed attempts
//! or when a new one is generated, at most 3 sends per account every 15
//! minutes summing every purpose.
//!
//! The code is never stored in clear: only its hash (`CodeHash`). There is at
//! most one live code per account, so generating another replaces the previous
//! one whatever its purpose (FR-031).

use std::fmt;

use thiserror::Error;

use super::secret::SecretText;
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

pub const CODE_DIGITS: usize = 6;
/// A code is valid for 10 minutes (BR-008).
pub const CODE_VALID_SECS: i64 = 600;
/// A code dies at its fifth failed attempt (BR-008).
pub const MAX_CODE_ATTEMPTS: u32 = 5;
/// At most 3 sends per account in the window (BR-008, BR-029).
pub const MAX_SENDS_IN_WINDOW: usize = 3;
/// Length of the window of sends, in seconds: 15 minutes (BR-008).
pub const SEND_WINDOW_SECS: i64 = 900;

const CODE_SPACE: u32 = 1_000_000;
/// Largest multiple of 10^6 that fits in a `u32`: draws above it are discarded
/// so `% 10^6` has no bias.
const UNBIASED_LIMIT: u32 = (u32::MAX / CODE_SPACE) * CODE_SPACE;

/// What a code is for (section 12): it must be presented for the same purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodePurpose {
	SecondFactor,
	Enrollment,
	Recovery,
}

impl CodePurpose {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::SecondFactor => "second_factor",
			Self::Enrollment => "enrollment",
			Self::Recovery => "recovery",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"second_factor" => Some(Self::SecondFactor),
			"enrollment" => Some(Self::Enrollment),
			"recovery" => Some(Self::Recovery),
			_ => None,
		}
	}
}

/// A freshly generated code, in clear: it only lives in memory and in the
/// email. `Debug` is redacted.
#[derive(Clone)]
pub struct OneTimeCode(SecretText);

impl OneTimeCode {
	/// Uniform in `000000..=999999` from the system CSPRNG.
	pub fn generate() -> Result<Self, getrandom::Error> {
		Self::from_draws(|| {
			let mut bytes = [0_u8; 4];
			getrandom::fill(&mut bytes)?;
			Ok(u32::from_le_bytes(bytes))
		})
	}

	fn from_draws(
		mut draw: impl FnMut() -> Result<u32, getrandom::Error>,
	) -> Result<Self, getrandom::Error> {
		loop {
			let value = draw()?;
			if value < UNBIASED_LIMIT {
				return Ok(Self(SecretText::new(format!(
					"{:0width$}",
					value % CODE_SPACE,
					width = CODE_DIGITS
				))));
			}
		}
	}

	/// Exactly 6 ASCII digits.
	pub fn is_well_formed(raw: &str) -> bool {
		raw.len() == CODE_DIGITS && raw.bytes().all(|b| b.is_ascii_digit())
	}

	pub fn secret(&self) -> &SecretText {
		&self.0
	}
}

impl fmt::Debug for OneTimeCode {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("OneTimeCode(<redacted>)")
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the stored code hash is empty or too long")]
pub struct InvalidCodeHash;

/// Hash of a code in the PHC string format of the hasher that produced it.
/// `Debug` and `Display` are redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct CodeHash(String);

impl CodeHash {
	/// Only the size is checked: the format belongs to the hasher adapter.
	pub fn restore(raw: &str) -> Result<Self, InvalidCodeHash> {
		if raw.is_empty() || raw.len() > 512 {
			Err(InvalidCodeHash)
		} else {
			Ok(Self(raw.to_owned()))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for CodeHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("CodeHash(<redacted>)")
	}
}

impl fmt::Display for CodeHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("<redacted>")
	}
}

/// The live code of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailCode {
	sub: Subject,
	purpose: CodePurpose,
	hash: CodeHash,
	issued_at: Timestamp,
	attempts: u32,
}

impl EmailCode {
	/// Business constructor: a new code was generated and sent at `now`.
	pub fn issue(sub: Subject, purpose: CodePurpose, hash: CodeHash, now: Timestamp) -> Self {
		Self {
			sub,
			purpose,
			hash,
			issued_at: now,
			attempts: 0,
		}
	}

	/// Rehydration from storage.
	pub fn restore(
		sub: Subject,
		purpose: CodePurpose,
		hash: CodeHash,
		issued_at: Timestamp,
		attempts: u32,
	) -> Self {
		Self {
			sub,
			purpose,
			hash,
			issued_at,
			attempts,
		}
	}

	pub fn expires_at(&self) -> Timestamp {
		self.issued_at.plus_secs(CODE_VALID_SECS)
	}

	/// Can this code still be accepted at `now` for `purpose`? It cannot once
	/// its 10 minutes elapsed (FR-033) or after 5 failed attempts (FR-034).
	pub fn is_usable_at(&self, purpose: CodePurpose, now: Timestamp) -> bool {
		self.purpose == purpose
			&& now.is_before(self.expires_at())
			&& self.attempts < MAX_CODE_ATTEMPTS
	}

	/// Has the code stopped being useful for good (expired or exhausted)? Its
	/// row can be deleted (section 12 retention).
	pub fn is_dead_at(&self, now: Timestamp) -> bool {
		!now.is_before(self.expires_at()) || self.attempts >= MAX_CODE_ATTEMPTS
	}

	/// A wrong code was presented.
	pub fn record_failure(&mut self) {
		self.attempts = self.attempts.saturating_add(1);
	}

	pub fn sub(&self) -> &Subject {
		&self.sub
	}

	pub fn purpose(&self) -> CodePurpose {
		self.purpose
	}

	pub fn hash(&self) -> &CodeHash {
		&self.hash
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	pub fn attempts(&self) -> u32 {
		self.attempts
	}
}

/// The rule of sends per account (FR-032, BR-008, BR-029).
pub struct SendLimit;

impl SendLimit {
	/// Sends strictly after this instant are inside the window at `now`: a send
	/// exactly 15 minutes old no longer counts (the example of FR-032 allows a
	/// new request at the 15th minute).
	pub fn window_start(now: Timestamp) -> Timestamp {
		now.plus_secs(-SEND_WINDOW_SECS)
	}

	/// When a new send is allowed, given the sends inside the window (oldest
	/// first); `None` if it is allowed now.
	pub fn retry_at(sends_in_window: &[Timestamp]) -> Option<Timestamp> {
		if sends_in_window.len() < MAX_SENDS_IN_WINDOW {
			return None;
		}
		let blocking = sends_in_window[sends_in_window.len() - MAX_SENDS_IN_WINDOW];
		Some(blocking.plus_secs(SEND_WINDOW_SECS))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(1_797_242_400 + offset)
	}

	fn sub() -> Subject {
		Subject::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10").unwrap()
	}

	fn code(purpose: CodePurpose) -> EmailCode {
		EmailCode::issue(sub(), purpose, CodeHash::restore("hash").unwrap(), at(0))
	}

	fn from_draws(draws: &[u32]) -> String {
		let mut iter = draws.iter().copied();
		OneTimeCode::from_draws(|| Ok(iter.next().expect("enough draws")))
			.unwrap()
			.secret()
			.expose()
			.to_owned()
	}

	#[test]
	fn a_generated_code_has_six_digits_zero_padded_and_unbiased() {
		assert!(OneTimeCode::is_well_formed(
			OneTimeCode::generate().unwrap().secret().expose()
		));
		assert_eq!(from_draws(&[0]), "000000");
		assert_eq!(from_draws(&[42]), "000042");
		assert_eq!(from_draws(&[999_999]), "999999");
		assert_eq!(from_draws(&[UNBIASED_LIMIT, u32::MAX, 123_456]), "123456");
		assert_eq!(from_draws(&[UNBIASED_LIMIT - 1]), "999999");
	}

	#[test]
	fn well_formed_means_exactly_six_ascii_digits() {
		assert!(OneTimeCode::is_well_formed("493027"));
		for bad in ["", "49302", "4930270", "49302a", "49 027", "４９３０２７"] {
			assert!(!OneTimeCode::is_well_formed(bad), "{bad:?}");
		}
	}

	// FR-033, BR-008: valid for 10 minutes, not a second more
	#[test]
	fn a_code_is_usable_until_ten_minutes_elapse() {
		let code = code(CodePurpose::SecondFactor);
		assert!(code.is_usable_at(CodePurpose::SecondFactor, at(0)));
		assert!(code.is_usable_at(CodePurpose::SecondFactor, at(CODE_VALID_SECS - 1)));
		assert!(!code.is_usable_at(CodePurpose::SecondFactor, at(CODE_VALID_SECS)));
		assert!(!code.is_usable_at(CodePurpose::SecondFactor, at(CODE_VALID_SECS + 60)));
		assert_eq!(code.expires_at(), at(600));
	}

	// FR-034, BR-008: the fifth failure kills it; four do not
	#[test]
	fn five_failed_attempts_exhaust_the_code() {
		let mut code = code(CodePurpose::SecondFactor);
		for failures in 1..=4 {
			code.record_failure();
			assert_eq!(code.attempts(), failures);
			assert!(
				code.is_usable_at(CodePurpose::SecondFactor, at(1)),
				"{failures}"
			);
			assert!(!code.is_dead_at(at(1)));
		}
		code.record_failure();
		assert!(!code.is_usable_at(CodePurpose::SecondFactor, at(1)));
		assert!(code.is_dead_at(at(1)));
	}

	#[test]
	fn a_code_serves_only_its_purpose() {
		let code = code(CodePurpose::Enrollment);
		assert!(code.is_usable_at(CodePurpose::Enrollment, at(1)));
		assert!(!code.is_usable_at(CodePurpose::SecondFactor, at(1)));
		assert!(!code.is_usable_at(CodePurpose::Recovery, at(1)));
		for purpose in [
			CodePurpose::SecondFactor,
			CodePurpose::Enrollment,
			CodePurpose::Recovery,
		] {
			assert_eq!(CodePurpose::parse(purpose.as_str()), Some(purpose));
		}
		assert_eq!(CodePurpose::parse("other"), None);
	}

	// FR-032: the 4th send inside 15 minutes is rejected and says when
	#[test]
	fn the_fourth_send_is_rejected_until_the_oldest_leaves_the_window() {
		let sends = [at(0), at(240), at(480)];
		assert_eq!(SendLimit::retry_at(&sends), Some(at(900)));
		assert_eq!(SendLimit::retry_at(&sends[1..]), None);
		assert_eq!(SendLimit::retry_at(&[]), None);
		// the window is open at its start
		assert_eq!(SendLimit::window_start(at(900)), at(0));
		assert_eq!(SendLimit::window_start(at(901)), at(1));
	}

	// NFR-007
	#[test]
	fn nothing_prints_the_code_or_its_hash() {
		let one = OneTimeCode::generate().unwrap();
		assert!(!format!("{one:?}").contains(one.secret().expose()));
		let hash = CodeHash::restore("$argon2id$secret").unwrap();
		assert!(!format!("{hash:?}{hash}").contains("secret"));
		assert!(CodeHash::restore("").is_err());
		assert!(CodeHash::restore(&"a".repeat(513)).is_err());
	}
}
