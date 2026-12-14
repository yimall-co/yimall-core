//! Puerto de cifrado del secreto TOTP en reposo (BR-026, NFR-006, decisión 11
//! del ODD).

use thiserror::Error;

use crate::identity_and_accounts::domain::{AccountId, EncryptedSecret, TotpSecret};

/// Fallo del cifrador. Nunca lleva el secreto, el texto cifrado ni la clave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SecretCipherError {
	/// No hay clave configurada (`IDP_ACCOUNTS_TOTP_KEY`): el segundo factor
	/// TOTP está deshabilitado y falla cerrado.
	#[error("el cifrado del segundo factor no está configurado")]
	NotConfigured,
	#[error("no se pudo cifrar el secreto")]
	EncryptionFailed,
	/// Clave equivocada, texto alterado o ligado a otra cuenta.
	#[error("no se pudo descifrar el secreto")]
	DecryptionFailed,
	#[error("el formato del secreto cifrado no es compatible")]
	UnsupportedFormat,
}

/// Cifra y descifra el secreto TOTP de una cuenta. El texto cifrado queda
/// ligado a la cuenta (AAD): copiado a otra no se descifra.
pub trait SecretCipher: Send + Sync {
	fn encrypt(
		&self,
		account: &AccountId,
		secret: &TotpSecret,
	) -> Result<EncryptedSecret, SecretCipherError>;

	fn decrypt(
		&self,
		account: &AccountId,
		sealed: &EncryptedSecret,
	) -> Result<TotpSecret, SecretCipherError>;
}
