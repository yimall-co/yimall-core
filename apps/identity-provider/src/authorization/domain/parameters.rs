//! `prompt`, `max_age` and the size limits of the request parameters.

use super::ProtocolError;

/// Longest `state` or `nonce`, in characters (BR-028).
pub const MAX_STATE_CHARS: usize = 512;
/// Largest `request` parameter, in bytes (BR-028).
pub const MAX_REQUEST_OBJECT_BYTES: usize = 64 * 1024;
/// Longest `login_hint`. The SPEC gives no limit; it matches `state`.
pub const MAX_LOGIN_HINT_CHARS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
	None,
	Login,
	Consent,
	SelectAccount,
	Create,
}

impl Prompt {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::None => "none",
			Self::Login => "login",
			Self::Consent => "consent",
			Self::SelectAccount => "select_account",
			Self::Create => "create",
		}
	}
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptSet(Vec<Prompt>);

impl PromptSet {
	/// FR-015: unknown values, or `none` with another one, are
	/// `invalid_request`.
	pub fn parse(raw: &str) -> Result<Self, ProtocolError> {
		let mut set = Vec::new();
		for part in raw.split(' ').filter(|part| !part.is_empty()) {
			let prompt = [
				Prompt::None,
				Prompt::Login,
				Prompt::Consent,
				Prompt::SelectAccount,
				Prompt::Create,
			]
			.into_iter()
			.find(|prompt| prompt.as_str() == part)
			.ok_or(ProtocolError::InvalidRequest)?;
			if !set.contains(&prompt) {
				set.push(prompt);
			}
		}
		if set.len() > 1 && set.contains(&Prompt::None) {
			return Err(ProtocolError::InvalidRequest);
		}
		Ok(Self(set))
	}

	pub fn contains(&self, prompt: Prompt) -> bool {
		self.0.contains(&prompt)
	}

	pub fn iter(&self) -> impl Iterator<Item = Prompt> + '_ {
		self.0.iter().copied()
	}
}

/// `max_age` in seconds (FR-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxAge(u64);

impl MaxAge {
	pub fn new(secs: u64) -> Self {
		Self(secs)
	}

	/// Only digits; a number too large to hold means "any age".
	pub fn parse(raw: &str) -> Result<Self, ProtocolError> {
		if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
			return Err(ProtocolError::InvalidRequest);
		}
		Ok(Self(raw.parse().unwrap_or(u64::MAX)))
	}

	pub fn secs(&self) -> u64 {
		self.0
	}
}
