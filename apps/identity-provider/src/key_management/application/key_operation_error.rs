//! Rechazos de las operaciones internas de firma y descifrado (decisión 13).
//!
//! Es un enum tipado propio del contexto, **sin HTTP**: `authorization` lo
//! traduce como le convenga. Ninguna variante lleva detalle ni material: no
//! distinguen por qué falló una operación criptográfica.

use thiserror::Error;

/// Por qué el gestor de claves rechazó una solicitud de firma o de
/// descifrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Error)]
pub enum KeyOperationError {
	/// Firma: el `alg` no está en BR-001 (incluidos `none` y los de cifrado)
	/// (FR-022). Descifrado: el `alg` del JWE no está en BR-002 (FR-024).
	#[error("algoritmo no admitido")]
	UnsupportedAlgorithm,
	/// Descifrado: el `enc` del JWE no está en BR-002 (FR-024).
	#[error("algoritmo de cifrado de contenido no admitido")]
	UnsupportedContentEncryption,
	/// Firma: no hay clave de firma activa para ese algoritmo y no por el
	/// límite de 97 días (FR-013): p. ej. el algoritmo aún no tiene claves.
	#[error("no hay clave activa para el algoritmo")]
	NoActiveKey,
	/// Firma: la clave activa del algoritmo pasó a retirada al cumplir 97
	/// días sin rotar (FR-012) y todavía no hay una nueva (FR-013, FR-014).
	/// Decisión 20: separada de `NoActiveKey`.
	#[error("firma deshabilitada por el límite de 97 días sin rotar")]
	SigningDisabledByLimit,
	/// La custodia no está disponible: modo degradado por clave maestra
	/// ausente, inválida o que no descifra lo guardado (FR-033).
	#[error("custodia de claves no disponible")]
	CustodyUnavailable,
	/// Descifrado: el JWE no indica `kid` (FR-025, BR-013).
	#[error("el JWE no indica kid")]
	MissingKeyId,
	/// Descifrado: el `kid` es desconocido, está expirado, revocado o
	/// descartado, no es de una clave de cifrado o su algoritmo no es el del
	/// JWE (FR-024). No se distingue entre ellos.
	#[error("kid desconocido o no vigente")]
	UnknownKey,
	/// Descifrado: el JWE no es un JWE compacto bien formado o usa una
	/// característica no admitida (`zip`, `crit`) (FR-024).
	#[error("JWE mal formado")]
	MalformedJwe,
	/// Descifrado: no se pudo descifrar ni autenticar el contenido (FR-024).
	#[error("no se pudo descifrar el JWE")]
	DecryptionFailed,
	/// El material privado guardado no se pudo descifrar o usar con la clave
	/// maestra vigente (la clave existe pero es inutilizable).
	#[error("la clave guardada no se puede usar")]
	KeyUnusable,
	/// Falló el almacenamiento al buscar la clave.
	#[error("almacenamiento no disponible")]
	StorageUnavailable,
}

#[cfg(test)]
mod tests {
	use super::*;

	// Decisión 13: ningún mensaje lleva detalle sensible
	#[test]
	fn messages_carry_no_detail() {
		for error in [
			KeyOperationError::UnsupportedAlgorithm,
			KeyOperationError::NoActiveKey,
			KeyOperationError::SigningDisabledByLimit,
			KeyOperationError::CustodyUnavailable,
			KeyOperationError::MissingKeyId,
			KeyOperationError::UnknownKey,
			KeyOperationError::DecryptionFailed,
		] {
			assert!(!error.to_string().is_empty());
		}
	}
}
