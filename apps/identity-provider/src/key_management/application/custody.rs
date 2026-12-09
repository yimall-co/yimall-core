//! Modo de custodia del material privado (FR-033).

use std::sync::Arc;

use super::ports::PrivateKeyCipher;

/// Por qué el gestor funciona en modo degradado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DegradedReason {
	/// `IDP_KEY_MASTER_KEY` no está configurada.
	MasterKeyMissing,
	/// `IDP_KEY_MASTER_KEY` está configurada pero no es una clave válida.
	MasterKeyInvalid,
	/// La clave maestra es válida pero no descifra el material guardado.
	MasterKeyRejected,
}

/// Estado de la custodia al arrancar: con cifrador disponible o degradada.
/// En modo degradado el servicio arranca y publica las claves públicas, pero
/// no genera, activa ni rota claves, ni firma, ni descifra (FR-033).
#[derive(Clone)]
pub enum Custody {
	Available(Arc<dyn PrivateKeyCipher>),
	Unavailable(DegradedReason),
}

impl std::fmt::Debug for Custody {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Available(_) => f.write_str("Custody::Available(<redacted>)"),
			Self::Unavailable(reason) => write!(f, "Custody::Unavailable({reason:?})"),
		}
	}
}
