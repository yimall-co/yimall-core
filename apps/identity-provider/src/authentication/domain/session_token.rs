//! Opaque session identifiers (section 12, NFR-005): the `sid` handed to
//! `authorization` and the session cookie value, which is random and different
//! from the `sid` (glossary). Only the hash of the cookie value is stored.

use thiserror::Error;

use super::opaque::{self, digest_type, secret_token};

/// A stored digest does not have the shape of a SHA-256 in hexadecimal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the digest is not a SHA-256 in hexadecimal")]
pub struct InvalidDigest;

/// The stored `sid` is not a token of this service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the session id does not have the shape of a generated token")]
pub struct InvalidSessionId;

/// Stable opaque session identifier (>= 128 random bits). It is delivered to
/// `authorization` to bind tokens to the session; it is not an authenticator
/// and not the cookie value, so a plain `Debug` is acceptable.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
	pub fn generate() -> Result<Self, getrandom::Error> {
		Ok(Self(opaque::generate()?))
	}

	/// Rehydrates a stored `sid`, checking only its shape.
	pub fn restore(raw: &str) -> Result<Self, InvalidSessionId> {
		opaque::is_well_formed(raw)
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidSessionId)
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

secret_token! {
	/// Session cookie value (`__Host-idp_session`). Rotates on every
	/// authentication (FR-047); only its [`SessionCookieHash`] is stored.
	SessionCookie => SessionCookieHash
}

digest_type! {
	/// Hash of a session cookie value: the only form that is stored.
	SessionCookieHash
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-046, section 12: the sid is not the cookie value
	#[test]
	fn a_sid_and_a_cookie_are_independent_random_values() {
		let sid = SessionId::generate().unwrap();
		let cookie = SessionCookie::generate().unwrap();
		assert_ne!(sid.as_str(), cookie.expose());
		assert_ne!(SessionId::generate().unwrap(), sid);
		assert_ne!(SessionCookie::generate().unwrap().expose(), cookie.expose());
	}

	#[test]
	fn the_sid_round_trips_and_rejects_foreign_shapes() {
		let sid = SessionId::generate().unwrap();
		assert_eq!(SessionId::restore(sid.as_str()), Ok(sid));
		for bad in ["", "abc", "not a token not a token not a token not!!"] {
			assert_eq!(SessionId::restore(bad), Err(InvalidSessionId), "{bad:?}");
		}
	}

	// NFR-005: the stored form is the hash, not the cookie value
	#[test]
	fn the_hash_is_deterministic_and_differs_from_the_value() {
		let cookie = SessionCookie::generate().unwrap();
		let again = SessionCookie::parse(cookie.expose()).unwrap();
		assert_eq!(cookie.hash(), again.hash());
		assert!(cookie.hash().matches(&again.hash()));
		assert_ne!(cookie.hash().as_str(), cookie.expose());
		assert_ne!(cookie.hash(), SessionCookie::generate().unwrap().hash());
		assert_eq!(
			SessionCookieHash::restore(cookie.hash().as_str()),
			Ok(cookie.hash())
		);
	}

	#[test]
	fn a_cookie_value_with_a_wrong_shape_does_not_parse() {
		for bad in ["", "short", &"a".repeat(44), &"!".repeat(43)] {
			assert!(SessionCookie::parse(bad).is_none(), "{bad:?}");
		}
		assert_eq!(
			SessionCookieHash::restore("not-a-digest"),
			Err(InvalidDigest)
		);
	}

	// NFR-007: neither the value nor its hash reach logs through Debug/Display
	#[test]
	fn debug_and_display_redact_the_value_and_its_hash() {
		let cookie = SessionCookie::generate().unwrap();
		let hash = cookie.hash();
		for shown in [
			format!("{cookie:?}"),
			format!("{cookie}"),
			format!("{hash:?}"),
			format!("{hash}"),
		] {
			assert!(shown.contains("<redacted>"), "{shown}");
			assert!(!shown.contains(cookie.expose()), "{shown}");
			assert!(!shown.contains(hash.as_str()), "{shown}");
		}
	}
}
