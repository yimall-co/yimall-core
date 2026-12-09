//! Quién ejecuta un cambio del ciclo de vida (FR-037).

use crate::shared_kernel::DomainError;

/// Identificador del administrador que opera la clave. Lo aporta quien lo
/// autentica; aquí solo se exige que sea un texto no vacío y razonable.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AdministratorId(String);

const MAX_ADMINISTRATOR_ID_LEN: usize = 128;

impl AdministratorId {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let valid = !raw.trim().is_empty()
			&& raw.len() <= MAX_ADMINISTRATOR_ID_LEN
			&& !raw.chars().any(char::is_control);
		if valid {
			Ok(Self(raw.to_owned()))
		} else {
			Err(DomainError::invalid_key(
				"identificador de administrador inválido",
			))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Actor de un cambio: el programador de rotación (proceso del propio
/// gestor, también en el arranque) o un administrador (SPEC, sección 12).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Actor {
	RotationScheduler,
	Administrator(AdministratorId),
}

impl Actor {
	/// Nombre estable del tipo de actor, para auditoría y persistencia.
	pub fn kind(&self) -> &'static str {
		match self {
			Self::RotationScheduler => "rotation_scheduler",
			Self::Administrator(_) => "administrator",
		}
	}

	pub fn administrator_id(&self) -> Option<&AdministratorId> {
		match self {
			Self::RotationScheduler => None,
			Self::Administrator(id) => Some(id),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_actor_kinds_are_stable() {
		assert_eq!(Actor::RotationScheduler.kind(), "rotation_scheduler");
		let admin = Actor::Administrator(AdministratorId::parse("admin-1").unwrap());
		assert_eq!(admin.kind(), "administrator");
		assert_eq!(admin.administrator_id().unwrap().as_str(), "admin-1");
		assert!(Actor::RotationScheduler.administrator_id().is_none());
	}

	#[test]
	fn administrator_ids_must_be_non_empty_printable_and_bounded() {
		for bad in ["", "   ", "a\nb", &"x".repeat(129)] {
			assert!(AdministratorId::parse(bad).is_err(), "{bad:?}");
		}
		assert!(AdministratorId::parse(&"x".repeat(128)).is_ok());
	}
}
