//! Typed identifiers and names.

use std::fmt;

use sha2::{Digest, Sha256};
use thiserror::Error;

/// A value without the shape of its type. It names the field and never
/// carries the rejected value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("invalid {0}")]
pub struct InvalidValue(pub &'static str);

const MAX_IDENTIFIER_BYTES: usize = 128;
const MAX_CLAIM_CHARS: usize = 256;

fn visible(raw: &str) -> bool {
	!raw.is_empty()
		&& raw.len() <= MAX_IDENTIFIER_BYTES
		&& raw.bytes().all(|b| b.is_ascii_graphic())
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
	};
}

text_type! {
	/// `sub`: the stable UUID version 4 of the account.
	Subject, "sub", is_uuid_v4
}
text_type! {
	/// `client_id` as `client-registry` hands it over.
	ClientId, "client_id", visible
}
text_type! {
	/// A scope (RFC 6749, section 3.3).
	Scope, "scope", |raw| visible(raw) && !raw.contains(['"', '\\'])
}
text_type! {
	/// Name of a claim asked with the `claims` parameter (BR-010). Only names
	/// are kept, never values.
	ClaimName, "claim", |raw| {
		!raw.is_empty()
			&& raw.chars().count() <= MAX_CLAIM_CHARS
			&& !raw.chars().any(char::is_control)
	}
}

impl Scope {
	pub const OFFLINE_ACCESS: &'static str = "offline_access";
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

/// Opaque identifier of a pending request of `authorization` (256 bits in
/// base64url). Whoever holds it can act on the request, so it is never logged
/// or stored in clear (NFR-010).
#[derive(Clone)]
pub struct RequestId(String);

impl RequestId {
	/// `None` if `authorization` cannot have issued it.
	pub fn parse(raw: &str) -> Option<Self> {
		let shaped = raw.len() == 43
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
		shaped.then(|| Self(raw.to_owned()))
	}

	/// The clear value, for the way back of the browser. Never log it.
	pub fn expose(&self) -> &str {
		&self.0
	}

	pub fn hash(&self) -> RequestHash {
		RequestHash(sha256_hex(&self.0))
	}

	/// Ties the screen of this request to the user who sees it (decision
	/// C-20), without telling who it is.
	pub fn shown_to(&self, sub: &Subject) -> String {
		sha256_hex(&format!("{}:{}", self.0, sub.as_str()))
	}
}

fn sha256_hex(text: &str) -> String {
	Sha256::digest(text.as_bytes())
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect()
}

impl fmt::Debug for RequestId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("RequestId(<redacted>)")
	}
}

/// SHA-256 of a [`RequestId`]: the only form that is stored.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RequestHash(String);

impl RequestHash {
	/// Text for the storage adapters; never for logs.
	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for RequestHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("RequestHash(<redacted>)")
	}
}

/// Who sends a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoticeSource {
	ClientRegistry,
	IdentityAndAccounts,
	/// The outbox of this context, towards its own subscriber.
	ConsentAndGrants,
}

impl NoticeSource {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::ClientRegistry => "client-registry",
			Self::IdentityAndAccounts => "identity-and-accounts",
			Self::ConsentAndGrants => "consent-and-grants",
		}
	}
}

/// Identifies a notice, so a repeated one is recognized (FR-043).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoticeId {
	source: NoticeSource,
	id: String,
}

impl NoticeId {
	pub fn new(source: NoticeSource, id: &str) -> Result<Self, InvalidValue> {
		visible(id)
			.then(|| Self {
				source,
				id: id.to_owned(),
			})
			.ok_or(InvalidValue("notice id"))
	}

	pub fn source(&self) -> NoticeSource {
		self.source
	}

	pub fn id(&self) -> &str {
		&self.id
	}
}
