//! The decoded form of a request to a client-authenticated endpoint (token,
//! revocation, introspection).

use std::fmt;

/// Decoded pairs. A parameter without value counts as omitted (RFC 6749, 3.2),
/// but it still counts as a repetition. `Debug` is redacted: the form carries
/// secrets and codes (NFR-004).
#[derive(Clone, Default)]
pub struct RequestForm(Vec<(String, String)>);

impl RequestForm {
	pub fn new(pairs: Vec<(String, String)>) -> Self {
		Self(pairs)
	}

	/// The value of a parameter that appears exactly once and is not empty.
	pub fn get(&self, name: &str) -> Option<&str> {
		let mut found = self.0.iter().filter(|(key, _)| key == name);
		match (found.next(), found.next()) {
			(Some((_, value)), None) if !value.is_empty() => Some(value),
			_ => None,
		}
	}

	/// Every non-empty value of a parameter that may repeat (`resource`).
	pub fn all(&self, name: &str) -> Vec<&str> {
		self.0
			.iter()
			.filter(|(key, value)| key == name && !value.is_empty())
			.map(|(_, value)| value.as_str())
			.collect()
	}

	/// The first non-empty value, even of a repeated parameter. Only to know
	/// who claims to be calling; never to process a request.
	pub(super) fn first(&self, name: &str) -> Option<&str> {
		self.0
			.iter()
			.find(|(key, value)| key == name && !value.is_empty())
			.map(|(_, value)| value.as_str())
	}

	/// FR-046. `resource` is the one that may repeat (RFC 8707, 2.2).
	pub fn has_repetitions(&self) -> bool {
		let mut names: Vec<&str> = self
			.0
			.iter()
			.map(|(name, _)| name.as_str())
			.filter(|name| *name != "resource")
			.collect();
		names.sort_unstable();
		names.windows(2).any(|pair| pair[0] == pair[1])
	}

	/// Control characters, or bytes that were not UTF-8.
	pub fn has_unreadable_text(&self) -> bool {
		self.0
			.iter()
			.any(|(name, value)| is_unreadable(name) || is_unreadable(value))
	}
}

pub(super) fn is_unreadable(text: &str) -> bool {
	text.chars()
		.any(|c| c.is_control() || c == char::REPLACEMENT_CHARACTER)
}

impl fmt::Debug for RequestForm {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("RequestForm(<redacted>)")
	}
}
