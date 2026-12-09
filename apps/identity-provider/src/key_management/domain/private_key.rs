//! Material privado: en claro (solo en memoria, zeroizado) y cifrado.

use std::fmt;

use zeroize::Zeroizing;

use super::Kid;
use crate::shared_kernel::DomainError;

/// Versión del formato de custodia (AES-256-GCM con nonce de 96 bits y AAD
/// `versión || kid`). Va en el AAD, así que no se puede cambiar sin descifrar.
pub const PRIVATE_KEY_FORMAT_VERSION: u8 = 1;
/// Longitud del nonce de AES-GCM (96 bits).
pub const NONCE_LEN: usize = 12;
/// Longitud de la etiqueta de autenticación de AES-GCM.
const TAG_LEN: usize = 16;

/// Clave privada en claro, PKCS#8 DER. Vive solo en memoria y se borra al
/// soltarla (`Zeroizing`). `Debug` está redactado (NFR-001); no es
/// comparable ni se serializa.
#[derive(Clone)]
pub struct PrivateKeyDer(Zeroizing<Vec<u8>>);

impl PrivateKeyDer {
	pub fn new(der: Vec<u8>) -> Result<Self, DomainError> {
		if der.is_empty() {
			return Err(DomainError::invalid_key("el material privado está vacío"));
		}
		Ok(Self(Zeroizing::new(der)))
	}

	/// Bytes PKCS#8 DER. Solo para cifrar o para usar la clave dentro del
	/// contexto; nunca se devuelve por una interfaz (FR-032).
	pub fn expose(&self) -> &[u8] {
		&self.0
	}
}

impl fmt::Debug for PrivateKeyDer {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("PrivateKeyDer(<redacted>)")
	}
}

/// Material privado cifrado con la clave maestra (FR-031): nonce aleatorio de
/// 96 bits y texto cifrado con su etiqueta. Es lo único que se persiste. No
/// es secreto en sí, pero `Debug` lo redacta de todos modos (NFR-001).
#[derive(Clone, PartialEq, Eq)]
pub struct EncryptedPrivateKey {
	format_version: u8,
	nonce: [u8; NONCE_LEN],
	ciphertext: Vec<u8>,
}

impl EncryptedPrivateKey {
	/// Valida solo la forma: el texto cifrado lleva al menos la etiqueta de
	/// autenticación. Si descifra o no, lo decide el puerto de cifrado.
	pub fn new(
		format_version: u8,
		nonce: [u8; NONCE_LEN],
		ciphertext: Vec<u8>,
	) -> Result<Self, DomainError> {
		if format_version == 0 || ciphertext.len() <= TAG_LEN {
			return Err(DomainError::invalid_key(
				"material privado cifrado con formato inválido",
			));
		}
		Ok(Self {
			format_version,
			nonce,
			ciphertext,
		})
	}

	pub fn format_version(&self) -> u8 {
		self.format_version
	}

	pub fn nonce(&self) -> &[u8; NONCE_LEN] {
		&self.nonce
	}

	pub fn ciphertext(&self) -> &[u8] {
		&self.ciphertext
	}

	/// Datos adicionales autenticados: versión de formato y `kid`. Atan el
	/// texto cifrado a su clave: copiarlo a la fila de otra no descifra.
	pub fn aad(kid: &Kid, format_version: u8) -> Vec<u8> {
		let mut aad = Vec::with_capacity(1 + kid.as_str().len());
		aad.push(format_version);
		aad.extend_from_slice(kid.as_str().as_bytes());
		aad
	}
}

impl fmt::Debug for EncryptedPrivateKey {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("EncryptedPrivateKey(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::key_management::domain::PublicJwk;

	// NFR-001: ni Debug ni Display del material lo revelan
	#[test]
	fn debug_never_shows_the_material() {
		let der = PrivateKeyDer::new(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x42]).unwrap();
		let rendered = format!("{der:?} {der:#?}");
		assert!(rendered.contains("<redacted>"));
		assert!(
			!rendered.contains("222") && !rendered.contains("DEAD") && !rendered.contains("dead")
		);
		let enc = EncryptedPrivateKey::new(1, [7; NONCE_LEN], vec![9; 40]).unwrap();
		let rendered = format!("{enc:?} {enc:#?}");
		assert!(rendered.contains("<redacted>"));
		assert!(!rendered.contains('9'));
	}

	#[test]
	fn the_plain_material_cannot_be_empty() {
		assert!(PrivateKeyDer::new(Vec::new()).is_err());
		assert_eq!(PrivateKeyDer::new(vec![1, 2]).unwrap().expose(), &[1, 2]);
	}

	#[test]
	fn the_encrypted_form_needs_a_version_and_at_least_a_tag() {
		assert!(EncryptedPrivateKey::new(0, [0; NONCE_LEN], vec![1; 40]).is_err());
		assert!(EncryptedPrivateKey::new(1, [0; NONCE_LEN], vec![1; 16]).is_err());
		let enc = EncryptedPrivateKey::new(1, [3; NONCE_LEN], vec![1; 17]).unwrap();
		assert_eq!(enc.format_version(), 1);
		assert_eq!(enc.nonce(), &[3; NONCE_LEN]);
		assert_eq!(enc.ciphertext().len(), 17);
	}

	// BR-009 / decisión 3: AAD = versión de formato + kid
	#[test]
	fn the_aad_binds_the_format_version_and_the_kid() {
		let kid = Kid::from_public_jwk(&PublicJwk::okp_ed25519(&[1; 32]).unwrap());
		let aad = EncryptedPrivateKey::aad(&kid, 1);
		assert_eq!(aad[0], 1);
		assert_eq!(&aad[1..], kid.as_str().as_bytes());
		assert_ne!(aad, EncryptedPrivateKey::aad(&kid, 2));
	}
}
