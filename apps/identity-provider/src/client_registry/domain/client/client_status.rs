//! Estado del cliente (BR-009).

use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientStatus {
	Active,
	/// Bloqueo reversible.
	Suspended,
	/// Bloqueo definitivo.
	Revoked,
}

impl ClientStatus {
	/// Para rehidratar desde almacenamiento.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"active" => Ok(Self::Active),
			"suspended" => Ok(Self::Suspended),
			"revoked" => Ok(Self::Revoked),
			other => Err(DomainError::invalid_client_metadata(format!(
				"estado de cliente desconocido: {other:?}"
			))),
		}
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Active => "active",
			Self::Suspended => "suspended",
			Self::Revoked => "revoked",
		}
	}

	/// BR-009: activo ↔ suspendido; activo o suspendido → revocado.
	/// Revocado es terminal y un estado no transita a sí mismo.
	pub fn can_transition_to(&self, next: Self) -> bool {
		matches!(
			(self, next),
			(Self::Active, Self::Suspended)
				| (Self::Suspended, Self::Active)
				| (Self::Active, Self::Revoked)
				| (Self::Suspended, Self::Revoked)
		)
	}

	pub fn is_active(&self) -> bool {
		matches!(self, Self::Active)
	}

	pub fn is_terminal(&self) -> bool {
		matches!(self, Self::Revoked)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use ClientStatus::*;

	// BR-009
	#[test]
	fn active_and_suspended_toggle() {
		assert!(Active.can_transition_to(Suspended));
		assert!(Suspended.can_transition_to(Active));
	}

	#[test]
	fn active_or_suspended_can_be_revoked() {
		assert!(Active.can_transition_to(Revoked));
		assert!(Suspended.can_transition_to(Revoked));
	}

	#[test]
	fn revoked_is_terminal() {
		assert!(!Revoked.can_transition_to(Active));
		assert!(!Revoked.can_transition_to(Suspended));
		assert!(!Revoked.can_transition_to(Revoked));
		assert!(Revoked.is_terminal());
		assert!(!Active.is_terminal());
		assert!(!Suspended.is_terminal());
	}

	#[test]
	fn a_state_cannot_transition_to_itself() {
		assert!(!Active.can_transition_to(Active));
		assert!(!Suspended.can_transition_to(Suspended));
	}

	#[test]
	fn only_active_operates() {
		assert!(Active.is_active());
		assert!(!Suspended.is_active());
		assert!(!Revoked.is_active());
	}

	#[test]
	fn as_str_round_trips() {
		for status in [Active, Suspended, Revoked] {
			assert_eq!(ClientStatus::parse(status.as_str()).unwrap(), status);
		}
		assert!(ClientStatus::parse("deleted").is_err());
	}
}
