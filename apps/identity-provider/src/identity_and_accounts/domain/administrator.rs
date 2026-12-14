//! Identidad del administrador autenticado (actor de la auditoría).

use thiserror::Error;

use super::account::AccountState;
use super::admin_role::AdminRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el identificador del administrador no es válido")]
pub struct InvalidAdministratorId;

/// Identificador del administrador que opera la API.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AdministratorId(String);

impl AdministratorId {
	pub fn parse(raw: &str) -> Result<Self, InvalidAdministratorId> {
		let valid = !raw.is_empty()
			&& raw.len() <= 128
			&& raw.chars().all(|c| !c.is_control() && !c.is_whitespace());
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidAdministratorId)
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Nivel de autenticación del access token (`acr`, FR-062): lo decide quien
/// emitió el token (`authentication`/`authorization`); este contexto solo lo
/// recibe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticationLevel {
	/// `acr=pwd`: solo contraseña.
	Password,
	/// `acr=mfa`: con segundo factor.
	MultiFactor,
}

/// Estado y rol de una cuenta, lo único que la comprobación necesita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdministratorStanding {
	pub state: AccountState,
	pub role: AdminRole,
}

impl AdministratorStanding {
	/// Administrador es una cuenta `activa` con el rol `admin` en este
	/// momento (FR-062, BR-021): desactivada o en borrado conserva el rol
	/// (FR-104) pero no opera.
	pub fn is_active_administrator(&self) -> bool {
		self.state == AccountState::Active && self.role.is_granted()
	}
}

/// Respuesta de la comprobación de administrador (US-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdministratorCheck {
	/// Administrador activo con `mfa` (FR-062).
	Administrator,
	/// Administrador activo pero con `acr` distinto de `mfa`: el contexto
	/// llamador responde según RFC 9470 (FR-095, FR-090).
	MfaRequired,
	/// Cuenta inexistente, sin el rol o no activa. Sea cual sea el `acr`: no
	/// se revela la falta de `mfa` a quien no es administrador.
	NotAdministrator,
}

impl AdministratorCheck {
	pub fn decide(standing: Option<AdministratorStanding>, level: AuthenticationLevel) -> Self {
		match standing {
			Some(standing) if standing.is_active_administrator() => match level {
				AuthenticationLevel::MultiFactor => Self::Administrator,
				AuthenticationLevel::Password => Self::MfaRequired,
			},
			_ => Self::NotAdministrator,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn standing(state: AccountState, role: AdminRole) -> Option<AdministratorStanding> {
		Some(AdministratorStanding { state, role })
	}

	// US-017 @FR-062 @FR-095 @FR-104
	#[test]
	fn the_check_depends_on_state_role_and_authentication_level() {
		use AccountState::*;
		use AdminRole::*;
		use AuthenticationLevel::*;
		let mfa = MultiFactor;
		assert_eq!(
			AdministratorCheck::decide(standing(Active, Granted), mfa),
			AdministratorCheck::Administrator
		);
		assert_eq!(
			AdministratorCheck::decide(standing(Active, Granted), Password),
			AdministratorCheck::MfaRequired
		);
		for (state, role) in [
			(Active, NotGranted),
			(Deactivated, Granted),
			(PendingDeletion, Granted),
			(Pending, Granted),
			(Deleted, Granted),
		] {
			for level in [mfa, Password] {
				assert_eq!(
					AdministratorCheck::decide(standing(state, role), level),
					AdministratorCheck::NotAdministrator,
					"{state:?} {role:?} {level:?}"
				);
			}
		}
		assert_eq!(
			AdministratorCheck::decide(None, mfa),
			AdministratorCheck::NotAdministrator
		);
	}

	#[test]
	fn only_visible_non_empty_identifiers_are_valid() {
		assert!(AdministratorId::parse("admin-1").is_ok());
		for bad in ["", "a b", "a\n", &"a".repeat(129)] {
			assert!(AdministratorId::parse(bad).is_err(), "{bad:?}");
		}
	}
}
