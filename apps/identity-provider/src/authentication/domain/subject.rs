//! The `sub` of the account the session belongs to (section 12). This context
//! neither creates nor owns it (BR-001): it only keeps the value that
//! `identity-and-accounts` issued, a UUID version 4 (OQ-001).

use std::fmt;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the subject is not a UUID version 4")]
pub struct InvalidSubject;

/// `sub` in lowercase with hyphens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Subject(String);

impl Subject {
	/// Checks the UUID v4 shape and normalizes to lowercase. It never
	/// generates a value: the owner is `identity-and-accounts`.
	pub fn restore(raw: &str) -> Result<Self, InvalidSubject> {
		let lower = raw.to_ascii_lowercase();
		let groups: Vec<&str> = lower.split('-').collect();
		let shape_ok = groups.len() == 5
			&& groups
				.iter()
				.zip([8, 4, 4, 4, 12])
				.all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()));
		let v4 =
			shape_ok && groups[2].starts_with('4') && groups[3].starts_with(['8', '9', 'a', 'b']);
		v4.then_some(Self(lower)).ok_or(InvalidSubject)
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for Subject {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn restore_accepts_only_uuid_v4_and_lowercases() {
		let ok = "7D4F0C1E-3B52-4A0E-9A53-0C4B1F5F2A10";
		assert_eq!(
			Subject::restore(ok).unwrap().as_str(),
			"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10"
		);
		for bad in [
			"",
			"u-42",
			"7d4f0c1e3b524a0e9a530c4b1f5f2a10",
			"7d4f0c1e-3b52-1a0e-9a53-0c4b1f5f2a10",
			"7d4f0c1e-3b52-4a0e-7a53-0c4b1f5f2a10",
			"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a1g",
			"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a100",
		] {
			assert_eq!(Subject::restore(bad), Err(InvalidSubject), "{bad:?}");
		}
	}
}
