//! Puertos de lectura por `sub` (CQRS-lite, ADR-002): sin transacción de
//! escritura ni `FOR UPDATE`, sobre el estado confirmado.
//!
//! - [`AccountQuery`]: estado y claims para `authorization` (US-013).
//! - [`AdministratorQuery`]: estado y rol para la comprobación de
//!   administrador (US-017).
//!
//! Ningún DTO lleva contraseña, hash, teléfono ni datos de factores.

use async_trait::async_trait;

use crate::identity_and_accounts::domain::{
	Account, AccountId, AccountState, AdministratorStanding, Alias, BirthDate, Email, PersonName,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Claims de la sección 12 de la SPEC que la cuenta tiene (FR-046). El
/// scope decide cuáles entrega `authorization`; aquí van todos los que haya.
///
/// - Sin `phone_number` ni `phone_number_verified` (FR-047, BR-016).
/// - Sin `picture` en este corte: la foto es US-005 (segundo corte); cuando
///   exista, será un claim opcional más.
/// - `preferred_username` solo si la cuenta tiene alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountClaims {
	pub sub: AccountId,
	pub email: Email,
	pub email_verified: bool,
	pub given_name: PersonName,
	pub family_name: PersonName,
	pub birthdate: BirthDate,
	pub preferred_username: Option<Alias>,
	/// Última modificación del perfil (claim `updated_at`).
	pub updated_at: Timestamp,
}

impl AccountClaims {
	/// Claim `name`: nombre y apellidos.
	pub fn name(&self) -> String {
		format!("{} {}", self.given_name.as_str(), self.family_name.as_str())
	}
}

/// Estado y claims de una cuenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
	pub state: AccountState,
	pub claims: AccountClaims,
	/// El último cambio de contraseña; `None` si no hubo.
	pub password_changed_at: Option<Timestamp>,
}

impl AccountView {
	/// Proyecta una cuenta rehidratada, sin credenciales ni teléfono.
	pub fn from_account(account: &Account) -> Self {
		let profile = account.profile();
		Self {
			state: account.state(),
			password_changed_at: account.password_changed_at(),
			claims: AccountClaims {
				sub: account.id().clone(),
				email: profile.email().clone(),
				email_verified: account.email_verified(),
				given_name: profile.given_name().clone(),
				family_name: profile.family_name().clone(),
				birthdate: profile.birth_date(),
				preferred_username: profile.alias().cloned(),
				updated_at: account.updated_at(),
			},
		}
	}
}

#[async_trait]
pub trait AccountQuery: Send + Sync {
	/// La cuenta con ese `sub`, en cualquier estado (el filtro de
	/// visibilidad es del caso de uso). `None` si no existe.
	async fn find_by_sub(&self, sub: &AccountId) -> Result<Option<AccountView>, DomainError>;
}

#[async_trait]
pub trait AdministratorQuery: Send + Sync {
	/// Estado y rol de la cuenta. `None` si no existe.
	async fn standing_by_sub(
		&self,
		sub: &AccountId,
	) -> Result<Option<AdministratorStanding>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AccountQuery>();
		assert_send_sync::<dyn AdministratorQuery>();
	}
}
