//! Puerto de cifrado del material privado (custodia, US-012).

use thiserror::Error;

use crate::key_management::domain::{EncryptedPrivateKey, Kid, PrivateKeyDer};

/// Fallo de custodia. Tipado y sin detalle: no distingue por qué falló el
/// descifrado (clave maestra errónea, texto manipulado o AAD distinto) ni
/// arrastra bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CustodyError {
	#[error("no se pudo cifrar el material privado")]
	EncryptionFailed,
	#[error("no se pudo descifrar el material privado")]
	DecryptionFailed,
	#[error("formato de material privado no admitido")]
	UnsupportedFormat,
}

/// Cifra y descifra el material privado con la clave maestra (FR-031,
/// BR-009). El `kid` forma parte de los datos autenticados: un texto cifrado
/// de una clave no descifra bajo el `kid` de otra.
pub trait PrivateKeyCipher: Send + Sync {
	fn encrypt(
		&self,
		kid: &Kid,
		material: &PrivateKeyDer,
	) -> Result<EncryptedPrivateKey, CustodyError>;

	fn decrypt(
		&self,
		kid: &Kid,
		encrypted: &EncryptedPrivateKey,
	) -> Result<PrivateKeyDer, CustodyError>;
}
