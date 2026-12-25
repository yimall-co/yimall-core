//! PKCE (RFC 7636), mandatory and only `S256` (BR-002).

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use super::{InvalidValue, ProtocolError};
use crate::shared_kernel::constant_time_eq;

/// A `code_challenge` of the `S256` method.
#[derive(Clone, PartialEq, Eq)]
pub struct CodeChallenge(String);

impl CodeChallenge {
	/// FR-011 to FR-013: challenge and method are mandatory, the method is
	/// `S256` and the challenge is 43 base64url characters without padding.
	pub fn parse(challenge: Option<&str>, method: Option<&str>) -> Result<Self, ProtocolError> {
		match (challenge, method) {
			(Some(challenge), Some("S256")) => {
				Self::restore(challenge).map_err(|_| ProtocolError::InvalidRequest)
			}
			_ => Err(ProtocolError::InvalidRequest),
		}
	}

	/// Rehydrates a stored challenge.
	pub fn restore(raw: &str) -> Result<Self, InvalidValue> {
		let valid = raw.len() == 43
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidValue("code_challenge"))
	}

	/// FR-058: BASE64URL(SHA-256(`code_verifier`)) equals the challenge.
	pub fn is_met_by(&self, verifier: &CodeVerifier) -> bool {
		let computed = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.0.as_bytes()));
		constant_time_eq(computed.as_bytes(), self.0.as_bytes())
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for CodeChallenge {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("CodeChallenge(<redacted>)")
	}
}

/// A `code_verifier`; a secret that is never stored (NFR-004).
pub struct CodeVerifier(String);

impl CodeVerifier {
	/// FR-057: 43 to 128 unreserved characters, or `invalid_request`.
	pub fn parse(raw: &str) -> Result<Self, ProtocolError> {
		let valid = (43..=128).contains(&raw.len())
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(ProtocolError::InvalidRequest)
	}
}

impl fmt::Debug for CodeVerifier {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("CodeVerifier(<redacted>)")
	}
}
