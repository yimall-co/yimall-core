//! Puerto de las primitivas criptográficas de JOSE (firma y descifrado).
//!
//! El formato de JWS y de JWE (cabeceras, partes, `kid`, `alg`, `enc`) lo
//! maneja la capa de aplicación; este puerto solo hace la criptografía con
//! las claves privadas, que el adaptador conoce como PKCS#8 DER.

use thiserror::Error;
use zeroize::Zeroizing;

use crate::key_management::domain::{Algorithm, ContentEncryption, PrivateKeyDer};

/// Fallo criptográfico. Sin detalle: no distingue la causa (clave mal
/// formada, relleno inválido, etiqueta que no coincide…) para no servir de
/// oráculo ni arrastrar material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("falló la operación criptográfica")]
pub struct JoseCryptoError;

/// Primitivas de firma JWS y de descifrado JWE.
pub trait JoseCrypto: Send + Sync {
	/// Firma `signing_input` (`BASE64URL(cabecera) "." BASE64URL(carga)`) con
	/// la clave privada de un algoritmo de firma de BR-001 y devuelve la
	/// firma en el formato de JWS: PKCS#1 v1.5 para RS256, `R || S` de 64
	/// bytes para ES256 y la firma Ed25519 para EdDSA.
	fn sign(
		&self,
		algorithm: Algorithm,
		key: &PrivateKeyDer,
		signing_input: &[u8],
	) -> Result<Vec<u8>, JoseCryptoError>;

	/// Recupera la clave de contenido (CEK) de un JWE con RSA-OAEP o
	/// RSA-OAEP-256 (BR-002).
	fn unwrap_cek(
		&self,
		algorithm: Algorithm,
		key: &PrivateKeyDer,
		encrypted_key: &[u8],
	) -> Result<Zeroizing<Vec<u8>>, JoseCryptoError>;

	/// Descifra y autentica el contenido de un JWE con la CEK. `aad` es el
	/// ASCII de la cabecera protegida en base64url (RFC 7516, sección 5.2).
	fn decrypt_content(
		&self,
		enc: ContentEncryption,
		cek: &[u8],
		iv: &[u8],
		aad: &[u8],
		ciphertext: &[u8],
		tag: &[u8],
	) -> Result<Vec<u8>, JoseCryptoError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn JoseCrypto>();
	}
}
