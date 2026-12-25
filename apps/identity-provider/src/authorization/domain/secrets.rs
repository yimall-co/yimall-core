//! Secret values (256 random bits in base64url, NFR-007) and their SHA-256
//! digests, the only form that is stored (NFR-003, NFR-004). `Debug` of both
//! is redacted.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use super::InvalidValue;
use crate::shared_kernel::constant_time_eq;

const SECRET_CHARS: usize = 43;

macro_rules! secret {
	($(#[$meta:meta])* $value:ident => $hash:ident) => {
		$(#[$meta])*
		#[derive(Clone)]
		pub struct $value(String);

		impl $value {
			/// Builds the value from bytes of a cryptographic generator.
			pub fn from_entropy(bytes: [u8; 32]) -> Self {
				Self(URL_SAFE_NO_PAD.encode(bytes))
			}

			/// A presented value; `None` if this service cannot have issued it.
			pub fn parse(raw: &str) -> Option<Self> {
				let shaped = raw.len() == SECRET_CHARS
					&& raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
				shaped.then(|| Self(raw.to_owned()))
			}

			/// The clear value, to hand it to its owner. Never log it.
			pub fn expose(&self) -> &str {
				&self.0
			}

			pub fn hash(&self) -> $hash {
				$hash(
					Sha256::digest(self.0.as_bytes())
						.iter()
						.map(|b| format!("{b:02x}"))
						.collect(),
				)
			}
		}

		impl fmt::Debug for $value {
			fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
				f.write_str(concat!(stringify!($value), "(<redacted>)"))
			}
		}

		/// Digest in lowercase hexadecimal.
		#[derive(Clone, PartialEq, Eq, Hash)]
		pub struct $hash(String);

		impl $hash {
			/// Rehydrates a stored digest.
			pub fn restore(raw: &str) -> Result<Self, InvalidValue> {
				let shaped = raw.len() == 64
					&& raw.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
				shaped
					.then(|| Self(raw.to_owned()))
					.ok_or(InvalidValue(stringify!($hash)))
			}

			/// Text for the storage adapters; never for logs.
			pub fn as_str(&self) -> &str {
				&self.0
			}

			/// Constant-time comparison.
			pub fn matches(&self, other: &Self) -> bool {
				constant_time_eq(self.0.as_bytes(), other.0.as_bytes())
			}
		}

		impl fmt::Debug for $hash {
			fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
				f.write_str(concat!(stringify!($hash), "(<redacted>)"))
			}
		}
	};
}

secret! {
	/// Value of an authorization code (FR-043).
	AuthorizationCodeValue => CodeHash
}
secret! {
	/// Value of a refresh token (BR-006).
	RefreshTokenValue => RefreshTokenHash
}
secret! {
	/// Opaque identifier of a pending request, the one `authentication` and
	/// `consent-and-grants` receive in the browser.
	PendingRequestId => PendingRequestHash
}
secret! {
	/// Value of the cookie that ties a pending request to the browser that
	/// started it (decision D-01).
	BrowserBinding => BrowserBindingHash
}
