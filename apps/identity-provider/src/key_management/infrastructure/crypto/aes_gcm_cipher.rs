//! Cifrado del material privado con AES-256-GCM (FR-031, BR-009).

use aes_gcm::aead::{Aead, Generate, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

use super::MasterKey;
use crate::key_management::application::ports::{CustodyError, PrivateKeyCipher};
use crate::key_management::domain::{
	EncryptedPrivateKey, Kid, NONCE_LEN, PRIVATE_KEY_FORMAT_VERSION, PrivateKeyDer,
};

/// Cifra con AES-256-GCM: nonce aleatorio de 96 bits por cifrado y AAD =
/// versión de formato + `kid`. La clave maestra se usa tal cual (sin KDF).
pub struct AesGcmPrivateKeyCipher {
	cipher: Aes256Gcm,
}

impl AesGcmPrivateKeyCipher {
	pub fn new(master_key: &MasterKey) -> Self {
		Self {
			cipher: Aes256Gcm::new(master_key.bytes().into()),
		}
	}
}

impl std::fmt::Debug for AesGcmPrivateKeyCipher {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("AesGcmPrivateKeyCipher(<redacted>)")
	}
}

impl PrivateKeyCipher for AesGcmPrivateKeyCipher {
	fn encrypt(
		&self,
		kid: &Kid,
		material: &PrivateKeyDer,
	) -> Result<EncryptedPrivateKey, CustodyError> {
		let nonce = Nonce::try_generate().map_err(|_| CustodyError::EncryptionFailed)?;
		let aad = EncryptedPrivateKey::aad(kid, PRIVATE_KEY_FORMAT_VERSION);
		let ciphertext = self
			.cipher
			.encrypt(
				&nonce,
				Payload {
					msg: material.expose(),
					aad: &aad,
				},
			)
			.map_err(|_| CustodyError::EncryptionFailed)?;
		let nonce_bytes: [u8; NONCE_LEN] = nonce
			.as_slice()
			.try_into()
			.map_err(|_| CustodyError::EncryptionFailed)?;
		EncryptedPrivateKey::new(PRIVATE_KEY_FORMAT_VERSION, nonce_bytes, ciphertext)
			.map_err(|_| CustodyError::EncryptionFailed)
	}

	fn decrypt(
		&self,
		kid: &Kid,
		encrypted: &EncryptedPrivateKey,
	) -> Result<PrivateKeyDer, CustodyError> {
		if encrypted.format_version() != PRIVATE_KEY_FORMAT_VERSION {
			return Err(CustodyError::UnsupportedFormat);
		}
		let nonce = Nonce::from(*encrypted.nonce());
		let aad = EncryptedPrivateKey::aad(kid, encrypted.format_version());
		let plain = self
			.cipher
			.decrypt(
				&nonce,
				Payload {
					msg: encrypted.ciphertext(),
					aad: &aad,
				},
			)
			.map_err(|_| CustodyError::DecryptionFailed)?;
		PrivateKeyDer::new(plain).map_err(|_| CustodyError::DecryptionFailed)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::key_management::domain::PublicJwk;
	use base64::Engine;
	use base64::engine::general_purpose::STANDARD;

	fn key(seed: u8) -> MasterKey {
		MasterKey::from_base64(&STANDARD.encode([seed; 32])).unwrap()
	}

	fn kid(seed: u8) -> Kid {
		Kid::from_public_jwk(&PublicJwk::okp_ed25519(&[seed; 32]).unwrap())
	}

	fn material() -> PrivateKeyDer {
		PrivateKeyDer::new(b"-material-privado-de-prueba-0123456789".to_vec()).unwrap()
	}

	// FR-031 / US-012: cifra y solo se descifra con la clave maestra
	#[test]
	fn round_trips_with_the_same_master_key_and_kid() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let encrypted = cipher.encrypt(&kid(1), &material()).unwrap();
		assert_eq!(encrypted.format_version(), PRIVATE_KEY_FORMAT_VERSION);
		let plain = cipher.decrypt(&kid(1), &encrypted).unwrap();
		assert_eq!(plain.expose(), material().expose());
	}

	// US-012 / NFR-001: el texto cifrado no contiene el material en claro
	#[test]
	fn the_ciphertext_does_not_contain_the_plain_material() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let encrypted = cipher.encrypt(&kid(1), &material()).unwrap();
		let plain = material();
		assert!(
			!encrypted
				.ciphertext()
				.windows(plain.expose().len())
				.any(|w| w == plain.expose())
		);
		// el material más los 16 bytes de la etiqueta
		assert_eq!(encrypted.ciphertext().len(), plain.expose().len() + 16);
	}

	// US-012: con otra clave maestra el descifrado falla
	#[test]
	fn decrypting_with_a_different_master_key_fails() {
		let encrypted = AesGcmPrivateKeyCipher::new(&key(1))
			.encrypt(&kid(1), &material())
			.unwrap();
		assert_eq!(
			AesGcmPrivateKeyCipher::new(&key(2))
				.decrypt(&kid(1), &encrypted)
				.unwrap_err(),
			CustodyError::DecryptionFailed
		);
	}

	// decisión 3: el AAD ata el texto cifrado a su kid
	#[test]
	fn the_ciphertext_does_not_decrypt_under_another_kid() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let encrypted = cipher.encrypt(&kid(1), &material()).unwrap();
		assert_eq!(
			cipher.decrypt(&kid(2), &encrypted).unwrap_err(),
			CustodyError::DecryptionFailed
		);
	}

	#[test]
	fn a_tampered_ciphertext_or_nonce_does_not_decrypt() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let encrypted = cipher.encrypt(&kid(1), &material()).unwrap();
		let mut bytes = encrypted.ciphertext().to_vec();
		bytes[0] ^= 0x01;
		let tampered =
			EncryptedPrivateKey::new(encrypted.format_version(), *encrypted.nonce(), bytes)
				.unwrap();
		assert!(cipher.decrypt(&kid(1), &tampered).is_err());
		let mut nonce = *encrypted.nonce();
		nonce[0] ^= 0x01;
		let tampered = EncryptedPrivateKey::new(
			encrypted.format_version(),
			nonce,
			encrypted.ciphertext().to_vec(),
		)
		.unwrap();
		assert!(cipher.decrypt(&kid(1), &tampered).is_err());
	}

	#[test]
	fn an_unknown_format_version_is_rejected() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let encrypted = cipher.encrypt(&kid(1), &material()).unwrap();
		let other =
			EncryptedPrivateKey::new(2, *encrypted.nonce(), encrypted.ciphertext().to_vec())
				.unwrap();
		assert_eq!(
			cipher.decrypt(&kid(1), &other).unwrap_err(),
			CustodyError::UnsupportedFormat
		);
	}

	// BR-009: el nonce es aleatorio por cifrado
	#[test]
	fn every_encryption_uses_a_fresh_nonce() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		let a = cipher.encrypt(&kid(1), &material()).unwrap();
		let b = cipher.encrypt(&kid(1), &material()).unwrap();
		assert_ne!(a.nonce(), b.nonce());
		assert_ne!(a.ciphertext(), b.ciphertext());
	}

	#[test]
	fn debug_is_redacted() {
		let cipher = AesGcmPrivateKeyCipher::new(&key(1));
		assert!(format!("{cipher:?}").contains("<redacted>"));
	}
}
