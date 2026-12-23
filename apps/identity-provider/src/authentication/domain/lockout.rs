//! Lockout of repeated failures per (identifier, IP) pair (US-010, FR-070,
//! FR-071, BR-011, BR-029).
//!
//! 10 failures inside a sliding window of 5 minutes block the pair for 300
//! seconds. The window is open at its start: a failure exactly 300 seconds old
//! no longer counts, so a block of 300 seconds clears the window it came from.
//! The identifier is never stored in clear: only its SHA-256 (NFR-007).

use super::opaque::{digest_hex, digest_type};
use super::request_context::SourceIp;
use crate::shared_kernel::Timestamp;

/// Failures inside the window that block the pair (BR-011).
pub const MAX_FAILURES: usize = 10;
/// Length of the sliding window of failures, in seconds (BR-011, BR-029).
pub const WINDOW_SECS: i64 = 300;
/// Length of the block, in seconds, and value of `Retry-After` (FR-071).
pub const BLOCK_SECS: i64 = 300;

digest_type! {
	/// SHA-256 of the normalized identifier typed by the user. The identifier
	/// is an email address (BR-003), which is personal data.
	IdentifierHash
}

impl IdentifierHash {
	/// Hash of the identifier as typed: trimmed and lowercase, so the same
	/// address cannot dodge the counter by changing its case or padding.
	pub fn of(identifier: &str) -> Self {
		Self(digest_hex(&identifier.trim().to_lowercase()))
	}
}

/// The (identifier, IP) pair the counter and the block belong to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttemptKey {
	identifier: IdentifierHash,
	ip: SourceIp,
}

impl AttemptKey {
	pub fn new(identifier: IdentifierHash, ip: SourceIp) -> Self {
		Self { identifier, ip }
	}

	pub fn of(identifier: &str, ip: SourceIp) -> Self {
		Self::new(IdentifierHash::of(identifier), ip)
	}

	pub fn identifier(&self) -> &IdentifierHash {
		&self.identifier
	}

	pub fn ip(&self) -> SourceIp {
		self.ip
	}
}

/// The numbers of BR-011 in one place.
pub struct LockoutPolicy;

impl LockoutPolicy {
	/// Failures strictly after this instant are inside the window at `now`.
	pub fn window_start(now: Timestamp) -> Timestamp {
		now.plus_secs(-WINDOW_SECS)
	}

	/// Do `failures` (counted inside the window) block the pair?
	pub fn blocks(failures: usize) -> bool {
		failures >= MAX_FAILURES
	}

	/// When a block triggered at `now` ends.
	pub fn block_until(now: Timestamp) -> Timestamp {
		now.plus_secs(BLOCK_SECS)
	}

	/// Seconds left of a block that ends at `until`, never below zero.
	pub fn remaining_secs(until: Timestamp, now: Timestamp) -> u64 {
		u64::try_from(now.secs_until(until)).unwrap_or(0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T0: i64 = 1_797_242_400;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + offset)
	}

	// BR-011
	#[test]
	fn the_policy_numbers_are_those_of_br_011() {
		assert_eq!((MAX_FAILURES, WINDOW_SECS, BLOCK_SECS), (10, 300, 300));
	}

	#[test]
	fn the_tenth_failure_blocks_and_the_ninth_does_not() {
		assert!(!LockoutPolicy::blocks(9));
		assert!(LockoutPolicy::blocks(10));
		assert!(LockoutPolicy::blocks(11));
	}

	#[test]
	fn the_window_starts_300_seconds_back_and_the_block_ends_300_seconds_ahead() {
		assert_eq!(LockoutPolicy::window_start(at(0)), at(-300));
		assert_eq!(LockoutPolicy::block_until(at(0)), at(300));
	}

	#[test]
	fn the_remaining_time_counts_down_and_never_goes_negative() {
		let until = at(300);
		assert_eq!(LockoutPolicy::remaining_secs(until, at(0)), 300);
		assert_eq!(LockoutPolicy::remaining_secs(until, at(299)), 1);
		assert_eq!(LockoutPolicy::remaining_secs(until, at(300)), 0);
		assert_eq!(LockoutPolicy::remaining_secs(until, at(900)), 0);
	}

	// NFR-007: the identifier is only stored hashed, normalized
	#[test]
	fn the_identifier_is_normalized_hashed_and_redacted() {
		let plain = IdentifierHash::of("ana@yimall.co");
		assert_eq!(plain, IdentifierHash::of("  ANA@Yimall.CO "));
		assert_ne!(plain, IdentifierHash::of("luis@yimall.co"));
		assert_ne!(plain, IdentifierHash::of(""));
		assert_eq!(plain.as_str().len(), 64);
		assert_ne!(plain.as_str(), "ana@yimall.co");
		assert!(!format!("{plain:?}{plain}").contains(plain.as_str()));
	}

	#[test]
	fn a_key_is_the_pair_and_ipv4_mapped_addresses_collapse() {
		let ip = |raw: &str| SourceIp::new(raw.parse().unwrap());
		let key = AttemptKey::of("ana@yimall.co", ip("203.0.113.5"));
		assert_eq!(
			key,
			AttemptKey::of("ANA@yimall.co", ip("::ffff:203.0.113.5"))
		);
		assert_ne!(key, AttemptKey::of("ana@yimall.co", ip("198.51.100.7")));
		assert_ne!(key, AttemptKey::of("luis@yimall.co", ip("203.0.113.5")));
		assert_eq!(key.ip(), ip("203.0.113.5"));
		assert_eq!(key.identifier(), &IdentifierHash::of("ana@yimall.co"));
	}
}
