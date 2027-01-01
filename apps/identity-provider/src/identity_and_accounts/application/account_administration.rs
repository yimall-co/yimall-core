//! Lo común a las operaciones del administrador sobre una cuenta (BR-023,
//! BR-030): sus rechazos, sus comprobaciones y cómo se guardan.
//!
//! Orden de los candados: **administradores, después el correo**. Quien llega
//! segundo ve lo que dejó el primero, así que dos operaciones simultáneas no
//! pueden dejar al servicio sin administradores activos.

use thiserror::Error;

use super::audit_trail::record_with_state;
use super::ports::{AdminAuthError, AdminIdentity, Transaction};
use crate::identity_and_accounts::domain::{
	Account, AccountAuditEvent, AccountEvent, AccountId, AccountState, AuditActor, AuditKind,
	RequestContext, StateChange,
};
use crate::shared_kernel::DomainError;

/// Por qué no se hizo la operación (BR-030).
#[derive(Debug, Error)]
pub enum AccountAdministrationError {
	#[error(transparent)]
	Authentication(#[from] AdminAuthError),
	/// El identificador de la cuenta está mal formado (FR-091).
	#[error("el identificador de la cuenta no es válido")]
	InvalidAccount,
	/// La cuenta no existe o está borrada (FR-092).
	#[error("la cuenta no existe")]
	NotFound,
	/// El estado de la cuenta no lo permite (FR-093, FR-103).
	#[error("el estado de la cuenta no permite este cambio")]
	InvalidTransition,
	/// Nadie se retira el rol, se desactiva ni se borra a sí mismo (FR-068).
	#[error("un administrador no puede hacer este cambio en su propia cuenta")]
	OwnAccount,
	/// No quedaría ningún administrador activo (FR-067).
	#[error("debe quedar al menos un administrador activo")]
	LastAdministrator,
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

/// FR-068.
pub(super) fn not_oneself(
	administrator: &AdminIdentity,
	sub: &AccountId,
) -> Result<(), AccountAdministrationError> {
	if sub.as_str() == administrator.id().as_str() {
		return Err(AccountAdministrationError::OwnAccount);
	}
	Ok(())
}

/// FR-067: quitar a `sub` deja otro administrador activo.
pub(super) async fn another_administrator_remains(
	tx: &mut dyn Transaction,
	sub: &AccountId,
) -> Result<(), AccountAdministrationError> {
	if tx
		.accounts()
		.has_active_administrator_other_than(sub)
		.await?
	{
		return Ok(());
	}
	Err(AccountAdministrationError::LastAdministrator)
}

/// El rol pudo perderse mientras la petición esperaba el candado. El actor del
/// token estático no es una cuenta y no tiene rol que mirar.
pub(super) async fn still_administrator(
	tx: &mut dyn Transaction,
	administrator: &AdminIdentity,
) -> Result<(), AccountAdministrationError> {
	let Ok(actor) = AccountId::restore(administrator.id().as_str()) else {
		return Ok(());
	};
	let active = tx
		.accounts()
		.find_by_id(&actor)
		.await?
		.is_some_and(|account| account.administrator_standing().is_active_administrator());
	if active {
		return Ok(());
	}
	Err(AdminAuthError::Forbidden.into())
}

/// La cuenta con el candado de su correo ya tomado, leída después de él.
/// `None` si no existe o está borrada. Si el correo cambió durante la espera, el
/// candado tomado ya no la protege: falla y se reintenta.
pub(super) async fn locked_account(
	tx: &mut dyn Transaction,
	sub: &AccountId,
) -> Result<Option<Account>, DomainError> {
	let Some(email) = tx
		.accounts()
		.find_by_id(sub)
		.await?
		.map(|account| account.email().clone())
	else {
		return Ok(None);
	};
	tx.accounts().lock_email(&email).await?;
	let Some(account) = tx.accounts().find_by_id(sub).await? else {
		return Ok(None);
	};
	if account.email() != &email {
		return Err(DomainError::unavailable(
			"el correo de la cuenta cambió mientras se esperaba",
		));
	}
	Ok(Some(account).filter(|account| account.state() != AccountState::Deleted))
}

/// Guarda la cuenta con la auditoría y los eventos de sus cambios (FR-073,
/// FR-107).
pub(super) async fn save(
	tx: &mut dyn Transaction,
	account: &Account,
	events: Vec<AccountEvent>,
	actor: &AuditActor,
	context: &RequestContext,
) -> Result<(), DomainError> {
	tx.accounts().save(account).await?;
	for event in events {
		record_change(tx, event, actor, context).await?;
	}
	Ok(())
}

/// Elimina los datos de la cuenta con su auditoría y su evento (FR-034).
pub(super) async fn erase(
	tx: &mut dyn Transaction,
	account: &Account,
	now: crate::shared_kernel::Timestamp,
	actor: &AuditActor,
	context: &RequestContext,
) -> Result<(), AccountAdministrationError> {
	let (erased, event) = account
		.erase(now)
		.map_err(|_| AccountAdministrationError::InvalidTransition)?;
	tx.accounts().erase(account, &erased).await?;
	record_change(tx, event, actor, context).await?;
	Ok(())
}

async fn record_change(
	tx: &mut dyn Transaction,
	event: AccountEvent,
	actor: &AuditActor,
	context: &RequestContext,
) -> Result<(), DomainError> {
	// FR-107: solo la cancelación del borrado dice a qué estado volvió, con
	// los literales que lee `audit-and-security`.
	let state = match &event {
		AccountEvent::StateChanged {
			change: StateChange::DeletionCanceled { back_to },
			..
		} => Some(if *back_to == AccountState::Active {
			"activa"
		} else {
			"desactivada"
		}),
		_ => None,
	};
	let (kind, account_id, at) = match event {
		AccountEvent::AdminRoleGranted { account_id, at } => {
			(AuditKind::AdminRoleGranted, account_id, at)
		}
		AccountEvent::AdminRoleRevoked { account_id, at } => {
			(AuditKind::AdminRoleRevoked, account_id, at)
		}
		AccountEvent::StateChanged {
			account_id,
			change,
			at,
		} => (kind_of(change), account_id, at),
		AccountEvent::ProfileUpdated { account_id, at } => {
			(AuditKind::ProfileUpdated, account_id, at)
		}
		AccountEvent::EmailChanged { account_id, at } => (AuditKind::EmailChanged, account_id, at),
		AccountEvent::PasswordChanged { account_id, at } => {
			(AuditKind::PasswordChanged, account_id, at)
		}
		// Los demás los registran sus propios casos de uso.
		_ => return Ok(()),
	};
	record_with_state(
		tx,
		AccountAuditEvent::of_account(kind, account_id, actor.clone(), context, at),
		state,
	)
	.await
}

fn kind_of(change: StateChange) -> AuditKind {
	match change {
		StateChange::Deactivated => AuditKind::AccountDeactivated,
		StateChange::Reactivated => AuditKind::AccountReactivated,
		StateChange::DeletionRequested => AuditKind::AccountDeletionRequested,
		StateChange::DeletionCanceled { .. } => AuditKind::AccountDeletionCanceled,
		StateChange::Deleted => AuditKind::AccountDeleted,
	}
}
