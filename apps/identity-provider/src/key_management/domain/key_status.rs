//! Estado del ciclo de vida de una clave (SPEC, sección 11).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyStatus {
	/// Publicada en el JWKS pero todavía no firma.
	Next,
	Active,
	/// Ya no es activa; sigue publicada para verificar tokens ya emitidos.
	Retired,
	/// Terminal: fuera del JWKS y sin material privado.
	Expired,
	/// Terminal: invalidada por el administrador.
	Revoked,
	/// Terminal: clave siguiente eliminada al revocar la activa (BR-008).
	Discarded,
}

impl KeyStatus {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Next => "next",
			Self::Active => "active",
			Self::Retired => "retired",
			Self::Expired => "expired",
			Self::Revoked => "revoked",
			Self::Discarded => "discarded",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		[
			Self::Next,
			Self::Active,
			Self::Retired,
			Self::Expired,
			Self::Revoked,
			Self::Discarded,
		]
		.into_iter()
		.find(|status| status.as_str() == raw)
		.ok_or_else(|| DomainError::invalid_key("estado de clave desconocido"))
	}

	/// ¿Va en el JWKS? Siguiente, activa y retirada (SPEC, sección 11).
	pub fn is_published(&self) -> bool {
		matches!(self, Self::Next | Self::Active | Self::Retired)
	}

	/// ¿Conserva el material privado? Las mismas tres; el resto lo destruye
	/// (BR-010).
	pub fn holds_private_material(&self) -> bool {
		self.is_published()
	}

	pub fn is_terminal(&self) -> bool {
		!self.is_published()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_round_trip() {
		for status in [
			KeyStatus::Next,
			KeyStatus::Active,
			KeyStatus::Retired,
			KeyStatus::Expired,
			KeyStatus::Revoked,
			KeyStatus::Discarded,
		] {
			assert_eq!(KeyStatus::parse(status.as_str()).unwrap(), status);
		}
		assert!(KeyStatus::parse("pending").is_err());
	}

	// SPEC §11: tabla de estados
	#[test]
	fn only_next_active_and_retired_are_published_and_keep_material() {
		assert!(KeyStatus::Next.is_published());
		assert!(KeyStatus::Active.holds_private_material());
		assert!(KeyStatus::Retired.is_published());
		for terminal in [KeyStatus::Expired, KeyStatus::Revoked, KeyStatus::Discarded] {
			assert!(!terminal.is_published());
			assert!(!terminal.holds_private_material());
			assert!(terminal.is_terminal());
		}
	}
}
