//! El rol `admin` (US-018: FR-065 a FR-068, FR-103, FR-104, BR-022, BR-023).
//!
//! Los dos casos de uso toman **primero** el candado de los administradores,
//! antes que el del correo: quien llega segundo ve lo que dejó el primero, y
//! dos retiros simultáneos no pueden dejar al Identity Provider sin nadie que
//! lo administre. Todo caso de uso que pueda quitar un administrador activo
//! debe tomarlo en ese mismo orden.

use std::sync::Arc;

use thiserror::Error;

use super::account_administration::{
	AccountAdministrationError, another_administrator_remains, locked_account, not_oneself, save,
	still_administrator,
};
use super::ports::{AdminAuthenticator, Clock, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountId, AccountState, AuditActor, Email, RequestContext,
};
use crate::shared_kernel::DomainError;

/// Qué hacer con el rol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminRoleChange {
	Grant,
	Revoke,
}

/// Otorga o retira el rol a otra cuenta activa (FR-066). Repetir un cambio ya
/// aplicado no hace nada ni deja evento.
pub struct ManageAdminRole {
	authenticator: Arc<dyn AdminAuthenticator>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl ManageAdminRole {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			unit_of_work,
			clock,
		}
	}

	/// La autenticación va antes que cualquier otra comprobación.
	pub async fn execute(
		&self,
		authorization: Option<&str>,
		sub: &str,
		change: AdminRoleChange,
		context: &RequestContext,
	) -> Result<(), AccountAdministrationError> {
		let administrator = self.authenticator.authenticate(authorization).await?;
		let sub =
			AccountId::restore(sub).map_err(|_| AccountAdministrationError::InvalidAccount)?;
		if change == AdminRoleChange::Revoke {
			not_oneself(&administrator, &sub)?;
		}

		let mut tx = self.unit_of_work.begin().await?;
		tx.accounts().lock_administrators().await?;
		let mut account = locked_account(tx.as_mut(), &sub)
			.await?
			.ok_or(AccountAdministrationError::NotFound)?;
		let now = self.clock.now();
		match change {
			AdminRoleChange::Grant => account.grant_admin_role(now),
			AdminRoleChange::Revoke => account.revoke_admin_role(now),
		}
		.map_err(|_| AccountAdministrationError::InvalidTransition)?;
		let events = account.pull_events();
		if events.is_empty() {
			return Ok(());
		}
		if change == AdminRoleChange::Revoke {
			another_administrator_remains(tx.as_mut(), &sub).await?;
		}
		still_administrator(tx.as_mut(), &administrator).await?;
		let actor = AuditActor::Administrator(administrator.id().clone());
		save(tx.as_mut(), &account, events, &actor, context).await?;
		tx.commit().await?;
		Ok(())
	}
}

/// Por qué el operador no pudo definir al primer administrador.
#[derive(Debug, Error)]
pub enum FirstAdministratorError {
	/// Alguna cuenta ya tiene el rol, aunque no esté activa: a los demás los
	/// nombran los administradores por la API (BR-022).
	#[error("ya hay un administrador: los demás se nombran por la API de administración")]
	AlreadyDefined,
	#[error("no hay ninguna cuenta con ese correo")]
	NotFound,
	#[error("la cuenta no está activa: debe verificar antes su correo")]
	NotActive,
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

/// El operador de despliegue define al primer administrador (FR-065). No
/// autentica a nadie: lo ejecuta quien ya controla el servidor y su base.
pub struct DefineFirstAdministrator {
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl DefineFirstAdministrator {
	pub fn new(unit_of_work: Arc<dyn UnitOfWork>, clock: Arc<dyn Clock>) -> Self {
		Self {
			unit_of_work,
			clock,
		}
	}

	pub async fn execute(&self, email: &str) -> Result<AccountId, FirstAdministratorError> {
		let email = Email::parse(email).map_err(|_| FirstAdministratorError::NotFound)?;
		let mut tx = self.unit_of_work.begin().await?;
		tx.accounts().lock_administrators().await?;
		if tx.accounts().has_administrator().await? {
			return Err(FirstAdministratorError::AlreadyDefined);
		}
		tx.accounts().lock_email(&email).await?;
		let mut account = tx
			.accounts()
			.find_by_email(&email)
			.await?
			.filter(|account| account.state() != AccountState::Deleted)
			.ok_or(FirstAdministratorError::NotFound)?;
		account
			.grant_admin_role(self.clock.now())
			.map_err(|_| FirstAdministratorError::NotActive)?;
		let events = account.pull_events();
		let context = RequestContext::none();
		save(tx.as_mut(), &account, events, &AuditActor::System, &context).await?;
		tx.commit().await?;
		Ok(account.id().clone())
	}
}
