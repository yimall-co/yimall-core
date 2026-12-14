//! Identificador de la cuenta, el `sub` (BR-017, FR-045): UUID versión 4,
//! opaco e inmutable.

use std::fmt;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el identificador de la cuenta no es un UUID versión 4")]
pub struct InvalidAccountId;

/// `sub` de la cuenta, en minúsculas y con guiones.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountId(String);

impl AccountId {
	/// Constructor de negocio: un `sub` nuevo, aleatorio (UUID v4).
	pub fn generate() -> Result<Self, getrandom::Error> {
		let mut bytes = [0_u8; 16];
		getrandom::fill(&mut bytes)?;
		bytes[6] = (bytes[6] & 0x0f) | 0x40;
		bytes[8] = (bytes[8] & 0x3f) | 0x80;
		let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
		Ok(Self(format!(
			"{}-{}-{}-{}-{}",
			&hex[0..8],
			&hex[8..12],
			&hex[12..16],
			&hex[16..20],
			&hex[20..32]
		)))
	}

	/// Rehidrata un `sub` guardado: comprueba la forma UUID v4, sin generar
	/// nada.
	pub fn restore(raw: &str) -> Result<Self, InvalidAccountId> {
		let lower = raw.to_ascii_lowercase();
		let groups: Vec<&str> = lower.split('-').collect();
		let shape_ok = groups.len() == 5
			&& groups
				.iter()
				.zip([8, 4, 4, 4, 12])
				.all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()));
		let v4 =
			shape_ok && groups[2].starts_with('4') && groups[3].starts_with(['8', '9', 'a', 'b']);
		if v4 {
			Ok(Self(lower))
		} else {
			Err(InvalidAccountId)
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for AccountId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-045: UUID versión 4
	#[test]
	fn a_generated_sub_is_a_distinct_uuid_v4() {
		let first = AccountId::generate().unwrap();
		let second = AccountId::generate().unwrap();
		assert_ne!(first, second);
		assert_eq!(AccountId::restore(first.as_str()).as_ref(), Ok(&first));
		assert_eq!(first.as_str().len(), 36);
		assert_eq!(first.as_str().as_bytes()[14], b'4');
	}

	#[test]
	fn restore_accepts_only_uuid_v4() {
		assert!(AccountId::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10").is_ok());
		assert!(AccountId::restore("7D4F0C1E-3B52-4A0E-9A53-0C4B1F5F2A10").is_ok());
		for bad in [
			"",
			"u-7",
			"7d4f0c1e-3b52-1a0e-9a53-0c4b1f5f2a10",
			"7d4f0c1e-3b52-4a0e-1a53-0c4b1f5f2a10",
			"7d4f0c1e3b524a0e9a530c4b1f5f2a10",
			"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a1g",
		] {
			assert_eq!(AccountId::restore(bad), Err(InvalidAccountId), "{bad}");
		}
	}
}
