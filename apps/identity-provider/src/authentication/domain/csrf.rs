//! CSRF token (NFR-011, decision 7): a random value that lives in a
//! `__Host-` cookie set before the login and that every state-changing request
//! must repeat in the `X-CSRF-Token` header (double submit), next to the check
//! of the `Origin` header.

use super::opaque::{digest_type, secret_token};

secret_token! {
	/// Random CSRF token (>= 128 bits). `Debug` and `Display` are redacted.
	CsrfToken => CsrfTokenHash
}

digest_type! {
	/// Digest of a CSRF token, used to compare two tokens in constant time.
	CsrfTokenHash
}

impl CsrfToken {
	/// Do both tokens carry the same value? Constant time.
	pub fn same_as(&self, other: &Self) -> bool {
		self.hash().matches(&other.hash())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// NFR-011, NFR-005
	#[test]
	fn a_token_is_random_comparable_in_constant_time_and_redacted() {
		let token = CsrfToken::generate().unwrap();
		let echoed = CsrfToken::parse(token.expose()).unwrap();
		assert!(token.same_as(&echoed));
		assert!(!token.same_as(&CsrfToken::generate().unwrap()));
		assert_eq!(token.expose().len(), 43);
		assert!(CsrfToken::parse("short").is_none());
		assert!(!format!("{token:?}{token}").contains(token.expose()));
	}
}
