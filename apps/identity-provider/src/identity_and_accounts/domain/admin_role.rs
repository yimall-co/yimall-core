//! Rol `admin` de la cuenta (BR-021, BR-022; sección 12 de la SPEC).
//!
//! Es un valor del dominio, no un claim. Se conserva si la cuenta pasa a
//! `desactivada` o `en borrado` (FR-104); quien lo otorga exige una cuenta
//! `activa` (FR-103, US-018, fuera de este corte). Que el rol cuente como
//! administrador depende además del estado: ver `AdministratorStanding`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminRole {
	Granted,
	NotGranted,
}

impl AdminRole {
	pub fn from_flag(granted: bool) -> Self {
		if granted {
			Self::Granted
		} else {
			Self::NotGranted
		}
	}

	pub fn is_granted(self) -> bool {
		self == Self::Granted
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_flag_round_trips() {
		assert_eq!(AdminRole::from_flag(true), AdminRole::Granted);
		assert_eq!(AdminRole::from_flag(false), AdminRole::NotGranted);
		assert!(AdminRole::Granted.is_granted());
		assert!(!AdminRole::NotGranted.is_granted());
	}
}
