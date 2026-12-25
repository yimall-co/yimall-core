//! Typed identifiers and opaque request strings.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::InvalidValue;
use super::parameters::MAX_STATE_CHARS;

const MAX_IDENTIFIER_BYTES: usize = 128;

fn visible(raw: &str, max: usize) -> bool {
	!raw.is_empty() && raw.len() <= max && raw.bytes().all(|b| b.is_ascii_graphic())
}

macro_rules! text_type {
	($(#[$meta:meta])* $name:ident, $field:literal, $valid:expr) => {
		$(#[$meta])*
		#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
		pub struct $name(String);

		impl $name {
			pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
				let valid: fn(&str) -> bool = $valid;
				valid(raw)
					.then(|| Self(raw.to_owned()))
					.ok_or(InvalidValue($field))
			}

			pub fn as_str(&self) -> &str {
				&self.0
			}
		}

		impl fmt::Display for $name {
			fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
				f.write_str(&self.0)
			}
		}
	};
}

text_type! {
	/// `client_id` as `client-registry` hands it over.
	ClientId, "client_id", |raw| visible(raw, MAX_IDENTIFIER_BYTES)
}
text_type! {
	/// `sub`: the stable UUID version 4 of the account (FR-080).
	Subject, "sub", is_uuid_v4
}
text_type! {
	/// `sid` of the session that `authentication` keeps.
	SessionId, "sid", |raw| visible(raw, MAX_IDENTIFIER_BYTES)
}
text_type! {
	/// `state` of a request, returned untouched (FR-123, BR-028).
	State, "state", opaque_parameter
}
text_type! {
	/// `nonce` of a request (FR-123, BR-028).
	Nonce, "nonce", opaque_parameter
}
text_type! {
	/// `jti` of a token (NFR-007).
	Jti, "jti", |raw| visible(raw, MAX_IDENTIFIER_BYTES)
}
text_type! {
	/// Identifier of a refresh token family. It is not a credential.
	FamilyId, "family id", |raw| visible(raw, MAX_IDENTIFIER_BYTES)
}

fn opaque_parameter(raw: &str) -> bool {
	raw.chars().count() <= MAX_STATE_CHARS && !raw.chars().any(char::is_control)
}

fn is_uuid_v4(raw: &str) -> bool {
	raw.len() == 36
		&& raw.char_indices().all(|(index, c)| match index {
			8 | 13 | 18 | 23 => c == '-',
			14 => c == '4',
			19 => matches!(c, '8' | '9' | 'a' | 'b'),
			_ => c.is_ascii_digit() || ('a'..='f').contains(&c),
		})
}

impl Jti {
	/// 128 random bits (NFR-007).
	pub fn from_entropy(bytes: [u8; 16]) -> Self {
		Self(URL_SAFE_NO_PAD.encode(bytes))
	}
}

impl FamilyId {
	/// 128 random bits (NFR-007).
	pub fn from_entropy(bytes: [u8; 16]) -> Self {
		Self(URL_SAFE_NO_PAD.encode(bytes))
	}
}

/// A `redirect_uri` that is registered for its client, character by character
/// (FR-004, BR-016 of `client-registry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectUri(String);

impl RedirectUri {
	/// `None` if `requested` is not one of `registered`: the caller shows the
	/// error page and never redirects.
	pub fn matching(requested: &str, registered: &[String]) -> Option<Self> {
		registered
			.iter()
			.any(|uri| uri == requested)
			.then(|| Self(requested.to_owned()))
	}

	/// Rehydrates a stored URI (it was registered when it was stored).
	pub fn restore(raw: &str) -> Result<Self, InvalidValue> {
		(!raw.is_empty())
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidValue("redirect_uri"))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}
