//! Clave maestra de la custodia (BR-009): 32 bytes en base64.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use thiserror::Error;
use zeroize::Zeroizing;

/// Longitud de la clave maestra: AES-256.
pub const MASTER_KEY_LEN: usize = 32;

/// Por qué una clave maestra configurada no sirve. Nunca incluye el valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MasterKeyError {
	#[error("la clave maestra no es base64 válido")]
	NotBase64,
	#[error("la clave maestra debe tener 32 bytes")]
	WrongLength,
}

/// Clave maestra AES-256. Se borra de memoria al soltarla, no se clona y su
/// `Debug` está redactado (NFR-001).
pub struct MasterKey(Zeroizing<[u8; MASTER_KEY_LEN]>);

impl MasterKey {
	/// Interpreta el valor de `IDP_KEY_MASTER_KEY`: base64 estándar de
	/// exactamente 32 bytes. Sin KDF: el valor es la clave.
	pub fn from_base64(raw: &str) -> Result<Self, MasterKeyError> {
		let decoded = Zeroizing::new(
			STANDARD
				.decode(raw.trim())
				.map_err(|_| MasterKeyError::NotBase64)?,
		);
		let bytes: [u8; MASTER_KEY_LEN] = decoded
			.as_slice()
			.try_into()
			.map_err(|_| MasterKeyError::WrongLength)?;
		Ok(Self(Zeroizing::new(bytes)))
	}

	pub(super) fn bytes(&self) -> &[u8; MASTER_KEY_LEN] {
		&self.0
	}
}

impl fmt::Debug for MasterKey {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("MasterKey(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn b64(len: usize) -> String {
		STANDARD.encode(vec![7_u8; len])
	}

	#[test]
	fn accepts_exactly_32_bytes_of_base64() {
		let key = MasterKey::from_base64(&b64(32)).unwrap();
		assert_eq!(key.bytes(), &[7_u8; 32]);
		// los espacios alrededor (p. ej. un salto de línea final) se toleran
		assert!(MasterKey::from_base64(&format!(" {}\n", b64(32))).is_ok());
	}

	#[test]
	fn rejects_other_lengths_and_non_base64_without_echoing_the_value() {
		for len in [0, 16, 31, 33, 64] {
			assert_eq!(
				MasterKey::from_base64(&b64(len)).unwrap_err(),
				MasterKeyError::WrongLength,
				"{len}"
			);
		}
		let error = MasterKey::from_base64("esto no es base64 ***").unwrap_err();
		assert_eq!(error, MasterKeyError::NotBase64);
		assert!(!error.to_string().contains("esto no es"));
	}

	// NFR-001
	#[test]
	fn debug_is_redacted() {
		let key = MasterKey::from_base64(&b64(32)).unwrap();
		let rendered = format!("{key:?}");
		assert_eq!(rendered, "MasterKey(<redacted>)");
		assert!(!rendered.contains(&b64(32)));
	}
}
