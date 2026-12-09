//! Algoritmos `enc` de cifrado del contenido de un JWE (BR-002).

use crate::shared_kernel::DomainError;

/// Cifrado del contenido admitido: A128CBC-HS256 y A256GCM (RFC 7518).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContentEncryption {
	A128CbcHs256,
	A256Gcm,
}

impl ContentEncryption {
	/// Los algoritmos `enc` admitidos, en orden estable.
	pub const ALL: [ContentEncryption; 2] = [Self::A128CbcHs256, Self::A256Gcm];

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::A128CbcHs256 => "A128CBC-HS256",
			Self::A256Gcm => "A256GCM",
		}
	}

	/// Interpreta el nombre exacto; cualquier otro se rechaza.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		Self::ALL
			.into_iter()
			.find(|enc| enc.as_str() == raw)
			.ok_or_else(|| DomainError::invalid_key("algoritmo `enc` no admitido"))
	}

	/// Longitud de la clave de contenido (CEK) en bytes: 32 en ambos casos
	/// (A128CBC-HS256 = clave MAC de 16 + clave AES de 16).
	pub fn cek_len(&self) -> usize {
		32
	}

	/// Longitud del vector de inicialización en bytes.
	pub fn iv_len(&self) -> usize {
		match self {
			Self::A128CbcHs256 => 16,
			Self::A256Gcm => 12,
		}
	}

	/// Longitud de la etiqueta de autenticación en bytes.
	pub fn tag_len(&self) -> usize {
		16
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-002: solo A128CBC-HS256 y A256GCM
	#[test]
	fn only_the_two_catalog_encs_parse() {
		for enc in ContentEncryption::ALL {
			assert_eq!(ContentEncryption::parse(enc.as_str()).unwrap(), enc);
		}
		for bad in ["A192GCM", "A128GCM", "A256CBC-HS512", "a256gcm", ""] {
			assert!(ContentEncryption::parse(bad).is_err(), "{bad}");
		}
	}

	#[test]
	fn sizes_follow_rfc_7518() {
		assert_eq!(ContentEncryption::A256Gcm.iv_len(), 12);
		assert_eq!(ContentEncryption::A128CbcHs256.iv_len(), 16);
		for enc in ContentEncryption::ALL {
			assert_eq!(enc.cek_len(), 32);
			assert_eq!(enc.tag_len(), 16);
		}
	}
}
