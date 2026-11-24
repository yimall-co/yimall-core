//! Identificador del cliente.

use std::fmt;

use crate::shared_kernel::DomainError;

const MIN_LEN: usize = 30;
const MAX_LEN: usize = 36;

/// `client_id`: alfanumérico ASCII de 30 a 36 caracteres (SPEC sección 12).
///
/// Solo valida el formato; generarlo criptográficamente (y garantizar que
/// nunca se reutilice, BR-010) es responsabilidad de la aplicación.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientId(String);

impl ClientId {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		if !raw.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
			return Err(DomainError::invalid_client_metadata(
				"client_id debe ser alfanumérico (ASCII)",
			));
		}
		if !(MIN_LEN..=MAX_LEN).contains(&raw.len()) {
			return Err(DomainError::invalid_client_metadata(format!(
				"client_id debe tener entre {MIN_LEN} y {MAX_LEN} caracteres"
			)));
		}
		Ok(Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for ClientId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	fn assert_invalid_metadata(result: Result<ClientId, crate::shared_kernel::DomainError>) {
		let error = result.expect_err("debía fallar");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn accepts_the_minimum_length_of_30() {
		let raw = "a".repeat(30);
		assert_eq!(ClientId::parse(&raw).unwrap().as_str(), raw);
	}

	#[test]
	fn accepts_the_maximum_length_of_36() {
		let raw = "aZ09".repeat(9);
		assert_eq!(raw.len(), 36);
		assert_eq!(ClientId::parse(&raw).unwrap().as_str(), raw);
	}

	#[test]
	fn rejects_29_characters() {
		assert_invalid_metadata(ClientId::parse(&"a".repeat(29)));
	}

	#[test]
	fn rejects_37_characters() {
		assert_invalid_metadata(ClientId::parse(&"a".repeat(37)));
	}

	#[test]
	fn rejects_empty() {
		assert_invalid_metadata(ClientId::parse(""));
	}

	#[test]
	fn rejects_non_alphanumeric_characters() {
		for bad in ["-", "_", " ", ".", "/", "é"] {
			let raw = format!("{}{bad}", "a".repeat(30));
			assert_invalid_metadata(ClientId::parse(&raw));
		}
	}

	#[test]
	fn rejects_non_ascii_alphanumerics_even_with_valid_char_count() {
		// 30 caracteres, todos letras Unicode no ASCII.
		assert_invalid_metadata(ClientId::parse(&"ñ".repeat(30)));
	}

	#[test]
	fn equality_is_by_value_and_display_renders_the_raw_id() {
		let raw = "b".repeat(32);
		let a = ClientId::parse(&raw).unwrap();
		let b = ClientId::parse(&raw).unwrap();
		assert_eq!(a, b);
		assert_eq!(a.to_string(), raw);
	}
}
