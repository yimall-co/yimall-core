//! Identifier of the administrator that operates the API of this context
//! (own copy, ADR-002).

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the administrator id is invalid")]
pub struct InvalidAdministratorId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AdministratorId(String);

impl AdministratorId {
	pub fn parse(raw: &str) -> Result<Self, InvalidAdministratorId> {
		let valid = !raw.is_empty()
			&& raw.len() <= 128
			&& raw.chars().all(|c| !c.is_control() && !c.is_whitespace());
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidAdministratorId)
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_visible_non_blank_ids_up_to_128_characters_are_valid() {
		assert!(AdministratorId::parse("admin-1").is_ok());
		assert!(AdministratorId::parse(&"a".repeat(128)).is_ok());
		for bad in ["", "a b", "a\n", &"a".repeat(129)] {
			assert!(AdministratorId::parse(bad).is_err(), "{bad:?}");
		}
	}
}
