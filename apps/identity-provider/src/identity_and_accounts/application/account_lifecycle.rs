//! El ciclo de vida de una cuenta: lo que hace el administrador (US-021) y la
//! eliminación de los datos cuando termina la gracia (US-010).

use std::sync::Arc;

use super::account_administration::{
	AccountAdministrationError, another_administrator_remains, erase, locked_account, not_oneself,
	save, still_administrator,
};
use super::audit_trail::record_best_effort;
use super::ports::{
	AdminAuthenticator, Clock, EmailContent, EmailMessage, EmailSender, HousekeepingStore,
	UnitOfWork,
};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AccountState, AuditActor, AuditKind, RequestContext,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Cuentas que una pasada de [`EraseDueAccounts`] lee de una vez.
const ERASURE_BATCH: usize = 100;

/// Qué hace el administrador con la cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleAction {
	/// FR-075.
	Deactivate,
	/// FR-076.
	Reactivate,
	/// FR-077; una pendiente se elimina al instante (FR-094).
	Delete,
	/// FR-078.
	CancelDeletion,
}

/// Cómo quedó la cuenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountLifecycle {
	pub sub: AccountId,
	pub state: AccountState,
	/// Cuándo se eliminarán sus datos, si está `en borrado`.
	pub deletion_due_at: Option<Timestamp>,
}

pub struct ManageAccountLifecycle {
	authenticator: Arc<dyn AdminAuthenticator>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	mailer: Arc<dyn EmailSender>,
}

impl ManageAccountLifecycle {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		mailer: Arc<dyn EmailSender>,
	) -> Self {
		Self {
			authenticator,
			unit_of_work,
			clock,
			mailer,
		}
	}

	/// La autenticación va antes que cualquier otra comprobación. El correo
	/// al usuario sale después de confirmar: si falla, el cambio queda y el
	/// fallo se audita (FR-081).
	pub async fn execute(
		&self,
		authorization: Option<&str>,
		sub: &str,
		action: LifecycleAction,
		context: &RequestContext,
	) -> Result<AccountLifecycle, AccountAdministrationError> {
		let administrator = self.authenticator.authenticate(authorization).await?;
		let sub =
			AccountId::restore(sub).map_err(|_| AccountAdministrationError::InvalidAccount)?;
		let removes = matches!(
			action,
			LifecycleAction::Deactivate | LifecycleAction::Delete
		);
		if removes {
			not_oneself(&administrator, &sub)?;
		}

		let mut tx = self.unit_of_work.begin().await?;
		tx.accounts().lock_administrators().await?;
		let mut account = locked_account(tx.as_mut(), &sub)
			.await?
			.ok_or(AccountAdministrationError::NotFound)?;
		if removes && account.administrator_standing().is_active_administrator() {
			another_administrator_remains(tx.as_mut(), &sub).await?;
		}
		still_administrator(tx.as_mut(), &administrator).await?;

		let now = self.clock.now();
		let actor = AuditActor::Administrator(administrator.id().clone());
		if action == LifecycleAction::Delete && account.state() == AccountState::Pending {
			erase(tx.as_mut(), &account, now, &actor, context).await?;
			tx.commit().await?;
			// FR-079: su correo nunca se verificó, no se avisa.
			return Ok(AccountLifecycle {
				sub,
				state: AccountState::Deleted,
				deletion_due_at: None,
			});
		}
		match action {
			LifecycleAction::Deactivate => account.deactivate(now),
			LifecycleAction::Reactivate => account.reactivate(now),
			LifecycleAction::Delete => account.request_deletion(None, now),
			LifecycleAction::CancelDeletion => account.cancel_deletion(now),
		}
		.map_err(|_| AccountAdministrationError::InvalidTransition)?;
		let events = account.pull_events();
		save(tx.as_mut(), &account, events, &actor, context).await?;
		tx.commit().await?;

		let deletion_due_at = account.deletion().map(|deletion| deletion.due_at);
		let notice = match action {
			LifecycleAction::Deactivate => Some(EmailContent::AccountDeactivatedNotice),
			LifecycleAction::Reactivate => Some(EmailContent::AccountReactivatedNotice),
			LifecycleAction::Delete => {
				deletion_due_at.map(|due_at| EmailContent::AccountDeletionNotice { due_at })
			}
			// FR-079 no lo nombra.
			LifecycleAction::CancelDeletion => None,
		};
		if let Some(content) = notice {
			let message = EmailMessage {
				recipient: account.email().clone(),
				content,
			};
			if self.mailer.send(message).await.is_err() {
				let failed = AccountAuditEvent::of_account(
					AuditKind::AccountNoticeFailed,
					sub.clone(),
					actor,
					context,
					self.clock.now(),
				);
				record_best_effort(&self.unit_of_work, failed).await;
			}
		}
		Ok(AccountLifecycle {
			sub,
			state: account.state(),
			deletion_due_at,
		})
	}
}

/// Elimina los datos de las cuentas cuya gracia terminó (FR-034). La ejecuta
/// la tarea periódica; cada cuenta va en su transacción.
#[derive(Clone)]
pub struct EraseDueAccounts {
	store: Arc<dyn HousekeepingStore>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl EraseDueAccounts {
	pub fn new(
		store: Arc<dyn HousekeepingStore>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			store,
			unit_of_work,
			clock,
		}
	}

	/// Una pasada, hasta que no quede ninguna vencida. Devuelve cuántas
	/// eliminó. Una cuenta que falla no impide eliminar las demás: la pasada
	/// termina con el error y la siguiente la reintenta.
	pub async fn run_once(&self) -> Result<u64, DomainError> {
		let now = self.clock.now();
		let mut erased = 0;
		loop {
			let due = self.store.due_deletions(now, ERASURE_BATCH).await?;
			let mut failure = None;
			let before = erased;
			for sub in &due {
				match self.erase_one(sub, now).await {
					Ok(true) => erased += 1,
					Ok(false) => {}
					Err(error) => failure = Some(error),
				}
			}
			if let Some(error) = failure {
				return Err(error);
			}
			// Un lote lleno del que no salió ninguna se repetiría siempre.
			if due.len() < ERASURE_BATCH || erased == before {
				return Ok(erased);
			}
		}
	}

	/// `false` si entre la lectura y el candado dejó de estar vencida.
	async fn erase_one(&self, sub: &AccountId, now: Timestamp) -> Result<bool, DomainError> {
		let mut tx = self.unit_of_work.begin().await?;
		let Some(account) = locked_account(tx.as_mut(), sub).await? else {
			return Ok(false);
		};
		let outcome = erase(
			tx.as_mut(),
			&account,
			now,
			&AuditActor::System,
			&RequestContext::none(),
		)
		.await;
		match outcome {
			Ok(()) => {
				tx.commit().await?;
				Ok(true)
			}
			Err(AccountAdministrationError::Unavailable(error)) => Err(error),
			Err(_) => Ok(false),
		}
	}
}
