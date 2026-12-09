//! Tipos de evento de auditoría (SPEC, sección 12).

use crate::key_management::domain::KeyEventKind;
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditEventType {
	Generation,
	Publication,
	Activation,
	Retirement,
	Expiration,
	Revocation,
	Discard,
	/// Fallo de la rotación automática (FR-011). Lo registra T-03.
	RotationFailure,
	/// Deshabilitación por límite de 97 días (FR-012). Lo registra T-03.
	LimitDisable,
}

impl AuditEventType {
	pub const ALL: [AuditEventType; 9] = [
		Self::Generation,
		Self::Publication,
		Self::Activation,
		Self::Retirement,
		Self::Expiration,
		Self::Revocation,
		Self::Discard,
		Self::RotationFailure,
		Self::LimitDisable,
	];

	/// Nombre estable para la persistencia y la API.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Generation => "key_generated",
			Self::Publication => "key_published",
			Self::Activation => "key_activated",
			Self::Retirement => "key_retired",
			Self::Expiration => "key_expired",
			Self::Revocation => "key_revoked",
			Self::Discard => "key_discarded",
			Self::RotationFailure => "rotation_failed",
			Self::LimitDisable => "disabled_by_limit",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		Self::ALL
			.into_iter()
			.find(|kind| kind.as_str() == raw)
			.ok_or_else(|| DomainError::invalid_key("tipo de evento de auditoría desconocido"))
	}
}

impl From<KeyEventKind> for AuditEventType {
	fn from(kind: KeyEventKind) -> Self {
		match kind {
			KeyEventKind::Generated => Self::Generation,
			KeyEventKind::Published => Self::Publication,
			KeyEventKind::Activated => Self::Activation,
			KeyEventKind::Retired => Self::Retirement,
			KeyEventKind::Expired => Self::Expiration,
			KeyEventKind::Revoked => Self::Revocation,
			KeyEventKind::Discarded => Self::Discard,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// SPEC §12: nueve tipos de evento
	#[test]
	fn there_are_nine_types_and_names_round_trip() {
		assert_eq!(AuditEventType::ALL.len(), 9);
		for kind in AuditEventType::ALL {
			assert_eq!(AuditEventType::parse(kind.as_str()).unwrap(), kind);
		}
		assert!(AuditEventType::parse("other").is_err());
	}

	#[test]
	fn every_key_event_has_its_audit_type() {
		assert_eq!(
			AuditEventType::from(KeyEventKind::Discarded),
			AuditEventType::Discard
		);
		assert_eq!(
			AuditEventType::from(KeyEventKind::Generated),
			AuditEventType::Generation
		);
	}
}
