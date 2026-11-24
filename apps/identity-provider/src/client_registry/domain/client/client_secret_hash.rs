//! Hash opaco del `client_secret` (NFR-002).

use std::fmt;

use crate::shared_kernel::{DomainError, constant_time_eq};

/// Hash ya calculado del `client_secret`.
///
/// El dominio nunca ve el secreto en claro: quien hashea es un puerto de la
/// capa de aplicación. La comparación es en tiempo constante y `Debug` no
/// imprime los bytes (NFR-003).
#[derive(Clone)]
pub struct ClientSecretHash(Vec<u8>);

impl ClientSecretHash {
	pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, DomainError> {
		if bytes.is_empty() {
			return Err(DomainError::invalid_client_metadata(
				"el hash del client_secret no puede estar vacío",
			));
		}
		Ok(Self(bytes))
	}

	pub fn as_bytes(&self) -> &[u8] {
		&self.0
	}

	/// Comparación en tiempo constante (FR-086).
	pub fn matches(&self, other: &Self) -> bool {
		constant_time_eq(&self.0, &other.0)
	}
}

impl PartialEq for ClientSecretHash {
	fn eq(&self, other: &Self) -> bool {
		self.matches(other)
	}
}

impl Eq for ClientSecretHash {}

impl fmt::Debug for ClientSecretHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("ClientSecretHash(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	#[test]
	fn rejects_an_empty_hash() {
		let error = ClientSecretHash::from_bytes(Vec::new()).expect_err("vacío");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	// FR-086: comparación del secreto vigente
	#[test]
	fn matches_only_an_identical_hash() {
		let stored = ClientSecretHash::from_bytes(vec![7; 32]).unwrap();
		assert!(stored.matches(&ClientSecretHash::from_bytes(vec![7; 32]).unwrap()));
		assert!(!stored.matches(&ClientSecretHash::from_bytes(vec![8; 32]).unwrap()));
		assert!(!stored.matches(&ClientSecretHash::from_bytes(vec![7; 31]).unwrap()));
	}

	#[test]
	fn equality_follows_the_constant_time_comparison() {
		let a = ClientSecretHash::from_bytes(vec![1, 2, 3]).unwrap();
		assert_eq!(a, ClientSecretHash::from_bytes(vec![1, 2, 3]).unwrap());
		assert_ne!(a, ClientSecretHash::from_bytes(vec![1, 2, 4]).unwrap());
	}

	// NFR-003: el hash no se imprime ni siquiera en `Debug`
	#[test]
	fn debug_never_prints_the_bytes() {
		let hash = ClientSecretHash::from_bytes(vec![222, 173, 190, 239]).unwrap();
		let rendered = format!("{hash:?}");
		assert!(!rendered.contains("222"), "{rendered}");
		assert!(rendered.contains("redacted"), "{rendered}");
	}

	#[test]
	fn exposes_the_bytes_for_persistence() {
		let hash = ClientSecretHash::from_bytes(vec![1, 2, 3]).unwrap();
		assert_eq!(hash.as_bytes(), &[1, 2, 3]);
	}
}
