//! Email address of the recipient of a message (own copy, ADR-002). The
//! account owner is `identity-and-accounts`; this value only travels to the
//! `EmailSender` port.

use std::fmt;

use thiserror::Error;

/// Maximum characters of an address (section 12 of `identity-and-accounts`).
pub const MAX_EMAIL_CHARS: usize = 254;
const MAX_LOCAL_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the email address is invalid")]
pub struct InvalidEmailAddress;

/// Normalized address: trimmed and lowercase, ASCII only.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct EmailAddress(String);

impl EmailAddress {
	/// Conservative shape check: one `@`, a non-empty local part of at most 64
	/// characters and a dotted domain, no whitespace or control characters.
	pub fn parse(raw: &str) -> Result<Self, InvalidEmailAddress> {
		let trimmed = raw.trim();
		if trimmed.is_empty()
			|| trimmed.len() > MAX_EMAIL_CHARS
			|| !trimmed.is_ascii()
			|| trimmed
				.chars()
				.any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
		{
			return Err(InvalidEmailAddress);
		}
		let (local, domain) = trimmed.split_once('@').ok_or(InvalidEmailAddress)?;
		let domain_ok = domain.contains('.')
			&& !domain.contains('@')
			&& !domain.starts_with(['.', '-'])
			&& !domain.ends_with(['.', '-'])
			&& !domain.contains("..");
		let local_ok = !local.is_empty()
			&& local.len() <= MAX_LOCAL_CHARS
			&& !local.starts_with('.')
			&& !local.ends_with('.')
			&& !local.contains("..");
		if domain_ok && local_ok {
			Ok(Self(trimmed.to_ascii_lowercase()))
		} else {
			Err(InvalidEmailAddress)
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Personal data: it never reaches logs through `Debug`.
impl fmt::Debug for EmailAddress {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("EmailAddress(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_valid_address_is_normalized() {
		assert_eq!(
			EmailAddress::parse("  Ana@Yimall.CO ").unwrap().as_str(),
			"ana@yimall.co"
		);
	}

	#[test]
	fn malformed_addresses_are_rejected() {
		for bad in [
			"",
			"ana",
			"@yimall.co",
			"ana@",
			"ana@yimall",
			"a b@yimall.co",
			"ana@@yimall.co",
			"ana@yimall..co",
			".ana@yimall.co",
			"ana.@yimall.co",
			"ana@.yimall.co",
			"anä@yimall.co",
			&format!("{}@yimall.co", "a".repeat(65)),
			&format!("a@{}.co", "b".repeat(260)),
		] {
			assert_eq!(
				EmailAddress::parse(bad),
				Err(InvalidEmailAddress),
				"{bad:?}"
			);
		}
	}

	#[test]
	fn debug_does_not_reveal_the_address() {
		let shown = format!("{:?}", EmailAddress::parse("ana@yimall.co").unwrap());
		assert!(!shown.contains("ana"), "{shown}");
	}
}
