//! Cifrado del secreto TOTP con AES-256-GCM (BR-026, NFR-006, decisión 11).
//!
//! Clave: `IDP_ACCOUNTS_TOTP_KEY`, 32 bytes en base64, propia de este
//! contexto (autonomía respecto de `IDP_KEY_MASTER_KEY`). Nonce aleatorio de
//! 96 bits por cifrado; el AAD liga el texto cifrado a la cuenta y a la
//! versión del formato: copiado a otra cuenta no se descifra. Referencia de
//! patrón: `key_management` (sin importarlo, ADR-002).

use std::fmt;

use aes_gcm::aead::{Aead, Generate, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use thiserror::Error;
use zeroize::Zeroizing;

use crate::identity_and_accounts::application::ports::{SecretCipher, SecretCipherError};
use crate::identity_and_accounts::domain::{
	AccountId, EncryptedSecret, NONCE_LEN, SECRET_FORMAT_VERSION, TotpSecret,
};

/// Variable de entorno de la clave de cifrado del secreto TOTP.
pub const TOTP_KEY_VAR: &str = "IDP_ACCOUNTS_TOTP_KEY";
const KEY_LEN: usize = 32;

/// Por qué una clave configurada no sirve. Nunca incluye el valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TotpKeyError {
	#[error("IDP_ACCOUNTS_TOTP_KEY no es base64 válido")]
	NotBase64,
	#[error("IDP_ACCOUNTS_TOTP_KEY debe tener 32 bytes")]
	WrongLength,
}

/// Clave AES-256 del secreto TOTP. Se borra de memoria al soltarla y su
/// `Debug` está redactado.
pub struct TotpKey(Zeroizing<[u8; KEY_LEN]>);

impl TotpKey {
	/// Interpreta el valor de la variable: base64 estándar de exactamente 32
	/// bytes, sin KDF. Se toleran espacios alrededor.
	pub fn from_base64(raw: &str) -> Result<Self, TotpKeyError> {
		let decoded = Zeroizing::new(
			STANDARD
				.decode(raw.trim())
				.map_err(|_| TotpKeyError::NotBase64)?,
		);
		let bytes: [u8; KEY_LEN] = decoded
			.as_slice()
			.try_into()
			.map_err(|_| TotpKeyError::WrongLength)?;
		Ok(Self(Zeroizing::new(bytes)))
	}
}

impl fmt::Debug for TotpKey {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("TotpKey(<redacted>)")
	}
}

pub struct AesGcmSecretCipher {
	cipher: Aes256Gcm,
}

impl AesGcmSecretCipher {
	pub fn new(key: &TotpKey) -> Self {
		Self {
			cipher: Aes256Gcm::new((&*key.0).into()),
		}
	}
}

impl fmt::Debug for AesGcmSecretCipher {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("AesGcmSecretCipher(<redacted>)")
	}
}

/// Datos autenticados: versión del formato y cuenta.
fn aad(account: &AccountId, version: u8) -> Vec<u8> {
	format!("idp-accounts:totp:v{version}:{account}").into_bytes()
}

impl SecretCipher for AesGcmSecretCipher {
	fn encrypt(
		&self,
		account: &AccountId,
		secret: &TotpSecret,
	) -> Result<EncryptedSecret, SecretCipherError> {
		let nonce = Nonce::try_generate().map_err(|_| SecretCipherError::EncryptionFailed)?;
		let ciphertext = self
			.cipher
			.encrypt(
				&nonce,
				Payload {
					msg: secret.expose_bytes(),
					aad: &aad(account, SECRET_FORMAT_VERSION),
				},
			)
			.map_err(|_| SecretCipherError::EncryptionFailed)?;
		let nonce_bytes: [u8; NONCE_LEN] = nonce
			.as_slice()
			.try_into()
			.map_err(|_| SecretCipherError::EncryptionFailed)?;
		EncryptedSecret::seal(nonce_bytes, &ciphertext)
			.map_err(|_| SecretCipherError::EncryptionFailed)
	}

	fn decrypt(
		&self,
		account: &AccountId,
		sealed: &EncryptedSecret,
	) -> Result<TotpSecret, SecretCipherError> {
		if sealed.format_version() != SECRET_FORMAT_VERSION {
			return Err(SecretCipherError::UnsupportedFormat);
		}
		let nonce_bytes: [u8; NONCE_LEN] = sealed
			.nonce()
			.try_into()
			.map_err(|_| SecretCipherError::DecryptionFailed)?;
		let plain = self
			.cipher
			.decrypt(
				&Nonce::from(nonce_bytes),
				Payload {
					msg: sealed.ciphertext(),
					aad: &aad(account, sealed.format_version()),
				},
			)
			.map_err(|_| SecretCipherError::DecryptionFailed)?;
		TotpSecret::from_bytes(plain).map_err(|_| SecretCipherError::DecryptionFailed)
	}
}

/// Cifrador de un despliegue **sin** `IDP_ACCOUNTS_TOTP_KEY`: el segundo
/// factor TOTP está deshabilitado y toda operación falla cerrada.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnconfiguredSecretCipher;

impl SecretCipher for UnconfiguredSecretCipher {
	fn encrypt(&self, _: &AccountId, _: &TotpSecret) -> Result<EncryptedSecret, SecretCipherError> {
		Err(SecretCipherError::NotConfigured)
	}

	fn decrypt(&self, _: &AccountId, _: &EncryptedSecret) -> Result<TotpSecret, SecretCipherError> {
		Err(SecretCipherError::NotConfigured)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn key(seed: u8) -> TotpKey {
		TotpKey::from_base64(&STANDARD.encode([seed; KEY_LEN])).unwrap()
	}

	fn account() -> AccountId {
		AccountId::generate().unwrap()
	}

	fn secret() -> TotpSecret {
		TotpSecret::from_bytes(b"12345678901234567890".to_vec()).unwrap()
	}

	#[test]
	fn round_trips_with_the_same_key_and_account() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let account = account();
		let sealed = cipher.encrypt(&account, &secret()).unwrap();
		assert_eq!(sealed.format_version(), SECRET_FORMAT_VERSION);
		let plain = cipher.decrypt(&account, &sealed).unwrap();
		assert_eq!(plain.expose_bytes(), secret().expose_bytes());
	}

	#[test]
	fn the_ciphertext_does_not_contain_the_plain_secret_and_adds_the_tag() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let sealed = cipher.encrypt(&account(), &secret()).unwrap();
		let plain = secret();
		assert!(
			!sealed
				.as_bytes()
				.windows(plain.expose_bytes().len())
				.any(|w| w == plain.expose_bytes())
		);
		assert_eq!(sealed.ciphertext().len(), plain.expose_bytes().len() + 16);
	}

	#[test]
	fn every_encryption_uses_a_fresh_nonce() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let account = account();
		let a = cipher.encrypt(&account, &secret()).unwrap();
		let b = cipher.encrypt(&account, &secret()).unwrap();
		assert_ne!(a.nonce(), b.nonce());
		assert_ne!(a.as_bytes(), b.as_bytes());
	}

	#[test]
	fn another_key_does_not_decrypt() {
		let account = account();
		let sealed = AesGcmSecretCipher::new(&key(1))
			.encrypt(&account, &secret())
			.unwrap();
		assert_eq!(
			AesGcmSecretCipher::new(&key(2))
				.decrypt(&account, &sealed)
				.unwrap_err(),
			SecretCipherError::DecryptionFailed
		);
	}

	// El AAD ata el texto cifrado a la cuenta.
	#[test]
	fn the_ciphertext_does_not_decrypt_under_another_account() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let sealed = cipher.encrypt(&account(), &secret()).unwrap();
		assert_eq!(
			cipher.decrypt(&account(), &sealed).unwrap_err(),
			SecretCipherError::DecryptionFailed
		);
	}

	#[test]
	fn tampering_with_any_byte_is_detected() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let account = account();
		let sealed = cipher.encrypt(&account, &secret()).unwrap();
		// Nonce, texto y etiqueta (la versión tiene su propio error).
		for index in 1..sealed.as_bytes().len() {
			let mut bytes = sealed.as_bytes().to_vec();
			bytes[index] ^= 0x01;
			let altered = EncryptedSecret::restore(bytes).unwrap();
			assert_eq!(
				cipher.decrypt(&account, &altered).unwrap_err(),
				SecretCipherError::DecryptionFailed,
				"byte {index}"
			);
		}
	}

	#[test]
	fn an_unknown_format_version_is_reported_as_unsupported() {
		let cipher = AesGcmSecretCipher::new(&key(1));
		let account = account();
		let mut bytes = cipher
			.encrypt(&account, &secret())
			.unwrap()
			.as_bytes()
			.to_vec();
		bytes[0] = SECRET_FORMAT_VERSION + 1;
		assert_eq!(
			cipher
				.decrypt(&account, &EncryptedSecret::restore(bytes).unwrap())
				.unwrap_err(),
			SecretCipherError::UnsupportedFormat
		);
	}

	#[test]
	fn the_key_must_be_32_bytes_of_base64_and_is_never_echoed() {
		assert!(TotpKey::from_base64(&format!(" {}\n", STANDARD.encode([7_u8; 32]))).is_ok());
		assert_eq!(
			TotpKey::from_base64("no es base64!").unwrap_err(),
			TotpKeyError::NotBase64
		);
		for len in [0, 16, 31, 33, 64] {
			assert_eq!(
				TotpKey::from_base64(&STANDARD.encode(vec![7_u8; len])).unwrap_err(),
				TotpKeyError::WrongLength,
				"{len} bytes"
			);
		}
		assert_eq!(format!("{:?}", key(1)), "TotpKey(<redacted>)");
		assert_eq!(
			format!("{:?}", AesGcmSecretCipher::new(&key(1))),
			"AesGcmSecretCipher(<redacted>)"
		);
	}

	#[test]
	fn without_a_key_every_operation_fails_closed() {
		let cipher = UnconfiguredSecretCipher;
		let account = account();
		assert_eq!(
			cipher.encrypt(&account, &secret()).unwrap_err(),
			SecretCipherError::NotConfigured
		);
		let sealed = AesGcmSecretCipher::new(&key(1))
			.encrypt(&account, &secret())
			.unwrap();
		assert_eq!(
			cipher.decrypt(&account, &sealed).unwrap_err(),
			SecretCipherError::NotConfigured
		);
	}
}
