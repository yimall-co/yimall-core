//! Browser identity and known browsers (BR-016, FR-073, FR-074, section 12).
//!
//! The browser identifier lives in its own persistent cookie (90 days). It
//! groups the sessions of a browser (BR-007) and marks it as known for an
//! account. Like the session cookie, only its hash is stored.

use super::opaque::{digest_type, secret_token};
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

/// A browser is known for 90 days after the last authentication with
/// credentials in it (BR-016, FR-074).
pub const KNOWN_BROWSER_SECS: i64 = 90 * 24 * 60 * 60;

secret_token! {
	/// Value of the persistent browser cookie (>= 128 random bits).
	BrowserId => BrowserIdHash
}

digest_type! {
	/// Hash of a browser identifier: the only form that is stored.
	BrowserIdHash
}

/// A browser where an account authenticated with credentials. Single source of
/// the 90-day rule; SSO never renews it (BR-029).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownBrowser {
	sub: Subject,
	browser: BrowserIdHash,
	last_authenticated_at: Timestamp,
}

impl KnownBrowser {
	/// Business constructor: the account just authenticated with credentials.
	pub fn authenticated(sub: Subject, browser: BrowserIdHash, now: Timestamp) -> Self {
		Self {
			sub,
			browser,
			last_authenticated_at: now,
		}
	}

	/// Rehydration from storage.
	pub fn restore(sub: Subject, browser: BrowserIdHash, last_authenticated_at: Timestamp) -> Self {
		Self {
			sub,
			browser,
			last_authenticated_at,
		}
	}

	/// Authentication with credentials renews the 90 days from `now`; the clock
	/// never moves the date backwards.
	pub fn renew(&mut self, now: Timestamp) {
		if now.is_after(self.last_authenticated_at) {
			self.last_authenticated_at = now;
		}
	}

	/// Is the browser still known at `now`? The last instant of the 90 days
	/// still counts.
	pub fn is_known_at(&self, now: Timestamp) -> bool {
		!now.is_after(self.expires_at())
	}

	pub fn expires_at(&self) -> Timestamp {
		self.last_authenticated_at.plus_secs(KNOWN_BROWSER_SECS)
	}

	pub fn sub(&self) -> &Subject {
		&self.sub
	}

	pub fn browser(&self) -> &BrowserIdHash {
		&self.browser
	}

	pub fn last_authenticated_at(&self) -> Timestamp {
		self.last_authenticated_at
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
	const T0: i64 = 1_796_896_800;

	fn known(at: i64) -> KnownBrowser {
		KnownBrowser::authenticated(
			Subject::restore(SUB).unwrap(),
			BrowserId::generate().unwrap().hash(),
			Timestamp::from_epoch_secs(at),
		)
	}

	// FR-074: 90 days from the authentication
	#[test]
	fn a_browser_is_known_for_90_days_after_the_authentication() {
		let browser = known(T0);
		assert_eq!(KNOWN_BROWSER_SECS, 7_776_000);
		assert!(browser.is_known_at(Timestamp::from_epoch_secs(T0)));
		assert!(browser.is_known_at(Timestamp::from_epoch_secs(T0 + KNOWN_BROWSER_SECS)));
		assert!(!browser.is_known_at(Timestamp::from_epoch_secs(T0 + KNOWN_BROWSER_SECS + 1)));
	}

	// BR-029: only a later credential authentication renews it
	#[test]
	fn renewing_moves_the_window_forward_but_never_back() {
		let mut browser = known(T0);
		browser.renew(Timestamp::from_epoch_secs(T0 + 1_000));
		assert_eq!(browser.last_authenticated_at().epoch_secs(), T0 + 1_000);
		browser.renew(Timestamp::from_epoch_secs(T0 + 10));
		assert_eq!(browser.last_authenticated_at().epoch_secs(), T0 + 1_000);
		assert_eq!(
			browser.expires_at().epoch_secs(),
			T0 + 1_000 + KNOWN_BROWSER_SECS
		);
	}

	#[test]
	fn the_browser_id_is_a_redacted_secret_with_a_stored_hash() {
		let id = BrowserId::generate().unwrap();
		assert_ne!(id.hash().as_str(), id.expose());
		assert!(!format!("{id:?}{id}{:?}", id.hash()).contains(id.expose()));
		assert_eq!(BrowserId::parse(id.expose()).unwrap().hash(), id.hash());
		assert!(BrowserId::parse("x").is_none());
	}
}
