//! Par `alg` + `enc` de cifrado ya resuelto (FR-045…FR-047).

/// Algoritmos de cifrado JWE de un metadato OIDC: `alg` (gestión de la
/// clave) y `enc` (cifrado del contenido). Solo existe tras validarse
/// contra la `AlgorithmPolicy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionAlgorithms {
	alg: String,
	enc: String,
}

impl EncryptionAlgorithms {
	pub(super) fn new(alg: impl Into<String>, enc: impl Into<String>) -> Self {
		Self {
			alg: alg.into(),
			enc: enc.into(),
		}
	}

	pub fn alg(&self) -> &str {
		&self.alg
	}

	pub fn enc(&self) -> &str {
		&self.enc
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-045 / FR-046 / FR-047: par `alg` + `enc` ya resuelto
	#[test]
	fn exposes_alg_and_enc() {
		let pair = EncryptionAlgorithms::new("RSA-OAEP", "A128CBC-HS256");
		assert_eq!(pair.alg(), "RSA-OAEP");
		assert_eq!(pair.enc(), "A128CBC-HS256");
		assert_eq!(pair, EncryptionAlgorithms::new("RSA-OAEP", "A128CBC-HS256"));
	}
}
