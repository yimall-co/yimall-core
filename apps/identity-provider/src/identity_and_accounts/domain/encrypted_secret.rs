//! Secreto TOTP cifrado en reposo (BR-026, NFR-006). El dominio solo conoce
//! su forma opaca: `versión (1 byte) ‖ nonce (12) ‖ texto cifrado + etiqueta
//! GCM (≥ 32)`. Quien cifra y descifra es el puerto `SecretCipher`.

use std::fmt;

use thiserror::Error;

use super::totp::MIN_SECRET_BYTES;

/// Versión del formato guardado; entra en la comprobación de quien descifra.
pub const SECRET_FORMAT_VERSION: u8 = 1;
/// Nonce de AES-GCM (96 bits).
pub const NONCE_LEN: usize = 12;
/// Etiqueta de autenticación de AES-GCM.
pub const TAG_LEN: usize = 16;
/// Menor tamaño posible: versión, nonce, etiqueta y el secreto más corto.
pub const MIN_ENCRYPTED_LEN: usize = 1 + NONCE_LEN + TAG_LEN + MIN_SECRET_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el secreto cifrado no tiene un formato válido")]
pub struct InvalidEncryptedSecret;

#[derive(Clone, PartialEq, Eq)]
pub struct EncryptedSecret(Vec<u8>);

impl EncryptedSecret {
	/// Ensambla un secreto recién cifrado con el formato vigente.
	pub fn seal(nonce: [u8; NONCE_LEN], ciphertext: &[u8]) -> Result<Self, InvalidEncryptedSecret> {
		let mut bytes = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
		bytes.push(SECRET_FORMAT_VERSION);
		bytes.extend_from_slice(&nonce);
		bytes.extend_from_slice(ciphertext);
		Self::restore(bytes)
	}

	/// Rehidrata un secreto guardado: solo comprueba el tamaño mínimo. La
	/// versión la valida quien descifra (un formato futuro no se descarta
	/// aquí).
	pub fn restore(bytes: Vec<u8>) -> Result<Self, InvalidEncryptedSecret> {
		if bytes.len() >= MIN_ENCRYPTED_LEN {
			Ok(Self(bytes))
		} else {
			Err(InvalidEncryptedSecret)
		}
	}

	pub fn as_bytes(&self) -> &[u8] {
		&self.0
	}

	pub fn format_version(&self) -> u8 {
		self.0[0]
	}

	pub fn nonce(&self) -> &[u8] {
		&self.0[1..=NONCE_LEN]
	}

	/// Texto cifrado con la etiqueta de autenticación al final.
	pub fn ciphertext(&self) -> &[u8] {
		&self.0[1 + NONCE_LEN..]
	}
}

impl fmt::Debug for EncryptedSecret {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("EncryptedSecret(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn seal_lays_out_version_nonce_and_ciphertext() {
		let sealed = EncryptedSecret::seal([7; NONCE_LEN], &[9; 40]).unwrap();
		assert_eq!(sealed.format_version(), SECRET_FORMAT_VERSION);
		assert_eq!(sealed.nonce(), &[7; NONCE_LEN]);
		assert_eq!(sealed.ciphertext(), &[9; 40]);
		assert_eq!(sealed.as_bytes().len(), 1 + NONCE_LEN + 40);
		let restored = EncryptedSecret::restore(sealed.as_bytes().to_vec()).unwrap();
		assert_eq!(restored, sealed);
	}

	#[test]
	fn rejects_secrets_shorter_than_the_minimum() {
		assert!(EncryptedSecret::restore(vec![1; MIN_ENCRYPTED_LEN - 1]).is_err());
		assert!(EncryptedSecret::restore(vec![1; MIN_ENCRYPTED_LEN]).is_ok());
		assert!(EncryptedSecret::seal([0; NONCE_LEN], &[0; TAG_LEN]).is_err());
	}

	#[test]
	fn debug_is_redacted() {
		let sealed = EncryptedSecret::seal([7; NONCE_LEN], &[9; 40]).unwrap();
		assert_eq!(format!("{sealed:?}"), "EncryptedSecret(<redacted>)");
	}
}
