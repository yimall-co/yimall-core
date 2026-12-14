//! Alias público (BR-009): de 3 a 30 letras, números, puntos o guiones
//! bajos, único sin distinguir mayúsculas.

use super::error::FieldRule;

pub const MIN_ALIAS_CHARS: usize = 3;
pub const MAX_ALIAS_CHARS: usize = 30;

/// Alias tal como lo escribió la persona (se conserva su capitalización para
/// mostrarlo como `preferred_username`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias(String);

impl Alias {
	pub fn parse(raw: &str) -> Result<Self, FieldRule> {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			return Err(FieldRule::Required);
		}
		if !trimmed
			.chars()
			.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
		{
			return Err(FieldRule::InvalidFormat);
		}
		let length = trimmed.len();
		if length < MIN_ALIAS_CHARS {
			return Err(FieldRule::TooShort);
		}
		if length > MAX_ALIAS_CHARS {
			return Err(FieldRule::TooLong);
		}
		Ok(Self(trimmed.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}

	/// Clave de unicidad (FR-016): el alias en minúsculas. «Ana.Gomez» y
	/// «ana.gomez» tienen la misma clave.
	pub fn uniqueness_key(&self) -> String {
		self.0.to_ascii_lowercase()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// US-004: «ab» y «ana gomez» se rechazan
	#[test]
	fn too_short_and_malformed_aliases_are_rejected() {
		assert_eq!(Alias::parse("ab"), Err(FieldRule::TooShort));
		assert_eq!(Alias::parse("ana gomez"), Err(FieldRule::InvalidFormat));
		assert_eq!(Alias::parse("ana-gomez"), Err(FieldRule::InvalidFormat));
		assert_eq!(Alias::parse(""), Err(FieldRule::Required));
	}

	#[test]
	fn the_length_bounds_are_3_and_30() {
		assert!(Alias::parse("abc").is_ok());
		assert!(Alias::parse(&"a".repeat(30)).is_ok());
		assert_eq!(Alias::parse(&"a".repeat(31)), Err(FieldRule::TooLong));
	}

	// FR-016, BR-009: sin distinguir mayúsculas
	#[test]
	fn aliases_that_differ_only_in_case_share_the_uniqueness_key() {
		let stored = Alias::parse("Ana.Gomez").unwrap();
		let requested = Alias::parse("ana.gomez").unwrap();
		assert_ne!(stored, requested);
		assert_eq!(stored.uniqueness_key(), requested.uniqueness_key());
		assert_eq!(stored.as_str(), "Ana.Gomez");
	}

	#[test]
	fn dots_and_underscores_are_allowed() {
		assert!(Alias::parse("a.b_c9").is_ok());
	}
}
