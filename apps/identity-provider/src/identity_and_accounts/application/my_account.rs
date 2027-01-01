//! Lo que la persona hace con su propia cuenta desde «Mi cuenta» (US-006 a
//! US-009). Quién es y cuándo se autenticó lo decide la sesión de las páginas:
//! aquí llega su `sub` ya comprobado.
//!
//! Candados, siempre en este orden: administradores (solo al borrar la
//! cuenta), y después los correos, ordenados por su valor cuando son dos.

use std::sync::Arc;

use thiserror::Error;

use super::account_administration::{locked_account, save};
use super::audit_trail::{record, record_best_effort};
use super::ports::{
	Clock, EmailContent, EmailMessage, EmailSender, PasswordHasher, Transaction, UnitOfWork,
};
use super::validate_account_data::{PasswordValidationError, ValidateAccountData};
use crate::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountAuditEvent, AccountId, AccountState, AuditActor, AuditKind,
	BrowserToken, CandidatePassword, Email, EmailChange, LimitDecision, PasswordRejection, Profile,
	ProfileValidationError, RawProfile, RequestContext, SEND_WINDOW_SECS, SecretText,
	SendReservation, SubmitOutcome, VerificationCode, evaluate_sends, window_start,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Los datos que la persona edita; el correo y la contraseña van aparte.
#[derive(Clone, Default)]
pub struct ProfileEdit {
	pub given_name: String,
	pub family_name: String,
	pub birth_date: String,
	pub alias: String,
	pub phone: String,
}

/// Lo que «Mi cuenta» muestra (FR-021).
#[derive(Clone)]
pub struct OwnAccount {
	pub profile: Profile,
	/// No puede borrarse a sí misma (FR-068).
	pub is_administrator: bool,
}

#[derive(Debug, Error)]
pub enum MyAccountError {
	/// La cuenta ya no está activa.
	#[error("la cuenta no está activa")]
	NotActive,
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

#[derive(Debug, Error)]
pub enum ProfileEditError {
	#[error(transparent)]
	Invalid(#[from] ProfileValidationError),
	/// FR-016.
	#[error("el alias ya está en uso")]
	AliasTaken,
	#[error(transparent)]
	Account(#[from] MyAccountError),
}

#[derive(Debug, Error)]
pub enum EmailChangeError {
	#[error("el correo no es válido")]
	Invalid,
	#[error("es el correo actual de la cuenta")]
	Current,
	#[error(transparent)]
	Account(#[from] MyAccountError),
}

#[derive(Debug, Error)]
pub enum EmailConfirmationError {
	/// Incorrecto, caducado, sustituido o sin cambio pendiente: igual.
	#[error("el código no es válido")]
	Rejected,
	/// FR-101.
	#[error("no se pudo cambiar el correo; inténtalo con otro")]
	Taken,
	#[error(transparent)]
	Account(#[from] MyAccountError),
}

#[derive(Debug, Error)]
pub enum PasswordChangeError {
	#[error(transparent)]
	Rejected(#[from] PasswordRejection),
	#[error(transparent)]
	Account(#[from] MyAccountError),
}

#[derive(Debug, Error)]
pub enum OwnDeletionError {
	/// FR-068.
	#[error("un administrador no puede borrar su propia cuenta")]
	Administrator,
	#[error(transparent)]
	Account(#[from] MyAccountError),
}

macro_rules! through_account {
	($($error:ty),+) => {
		$(impl From<DomainError> for $error {
			fn from(error: DomainError) -> Self {
				Self::Account(error.into())
			}
		})+
	};
}
through_account!(
	ProfileEditError,
	EmailChangeError,
	EmailConfirmationError,
	PasswordChangeError,
	OwnDeletionError
);

pub struct MyAccountPorts {
	pub clock: Arc<dyn Clock>,
	pub hasher: Arc<dyn PasswordHasher>,
	pub validation: ValidateAccountData,
	pub unit_of_work: Arc<dyn UnitOfWork>,
	pub mailer: Arc<dyn EmailSender>,
	/// Página que confirma la cancelación del borrado: el enlace del correo es
	/// esta dirección con el token.
	pub cancel_deletion_url: String,
}

pub struct MyAccount {
	ports: MyAccountPorts,
}

fn by_themselves(sub: &AccountId) -> AuditActor {
	AuditActor::Account(sub.clone())
}

fn no_randomness(_: getrandom::Error) -> DomainError {
	DomainError::unavailable("no se pudo obtener aleatoriedad")
}

impl MyAccount {
	pub fn new(ports: MyAccountPorts) -> Self {
		Self { ports }
	}

	/// La cuenta con el candado de su correo, solo si está activa.
	async fn active(
		&self,
		tx: &mut dyn Transaction,
		sub: &AccountId,
	) -> Result<Account, MyAccountError> {
		locked_account(tx, sub)
			.await?
			.filter(|account| account.state() == AccountState::Active)
			.ok_or(MyAccountError::NotActive)
	}

	/// FR-021. Lectura sin candados.
	pub async fn view(&self, sub: &AccountId) -> Result<OwnAccount, MyAccountError> {
		let mut tx = self.ports.unit_of_work.begin().await?;
		tx.accounts()
			.find_by_id(sub)
			.await?
			.filter(|account| account.state() == AccountState::Active)
			.map(|account| OwnAccount {
				profile: account.profile().clone(),
				is_administrator: account.administrator_standing().is_active_administrator(),
			})
			.ok_or(MyAccountError::NotActive)
	}

	/// FR-022.
	pub async fn update_profile(
		&self,
		sub: &AccountId,
		edit: &ProfileEdit,
		context: &RequestContext,
	) -> Result<(), ProfileEditError> {
		let mut tx = self.ports.unit_of_work.begin().await?;
		let mut account = self.active(tx.as_mut(), sub).await?;
		let profile = self.ports.validation.validate_profile(&RawProfile {
			email: account.email().as_str().to_owned(),
			given_name: edit.given_name.clone(),
			family_name: edit.family_name.clone(),
			birth_date: edit.birth_date.clone(),
			alias: Some(edit.alias.clone()),
			phone: Some(edit.phone.clone()),
		})?;
		if let Some(alias) = profile.alias()
			&& tx.accounts().alias_taken(alias, Some(sub)).await?
		{
			return Err(ProfileEditError::AliasTaken);
		}
		account
			.update_profile(profile, self.ports.clock.now())
			.map_err(|_| MyAccountError::NotActive)?;
		let events = account.pull_events();
		if events.is_empty() {
			return Ok(());
		}
		match save(tx.as_mut(), &account, events, &by_themselves(sub), context).await {
			// Otra cuenta lo tomó entre la comprobación y el guardado.
			Err(DomainError::Conflict { detail }) if detail == ALIAS_CONFLICT => {
				return Err(ProfileEditError::AliasTaken);
			}
			saved => saved?,
		}
		tx.commit().await?;
		Ok(())
	}

	/// El correo que espera su código, si hay alguno.
	pub async fn pending_email(&self, sub: &AccountId) -> Result<Option<Email>, DomainError> {
		let mut tx = self.ports.unit_of_work.begin().await?;
		Ok(tx
			.email_changes()
			.find(sub)
			.await?
			.map(|change| change.new_email().clone()))
	}

	/// FR-024, FR-026, FR-008: envía un código al correo nuevo. Si es de otra
	/// cuenta, el código no se envía a nadie y su dueño recibe un aviso; la
	/// respuesta y el trabajo son los mismos.
	pub async fn request_email_change(
		&self,
		sub: &AccountId,
		raw: &str,
		context: &RequestContext,
	) -> Result<(), EmailChangeError> {
		let email = Email::parse(raw).map_err(|_| EmailChangeError::Invalid)?;
		let code = VerificationCode::generate().map_err(no_randomness)?;
		let code_hash = self
			.ports
			.hasher
			.hash(&code.as_candidate())
			.await
			.map_err(|_| DomainError::unavailable("no se pudo calcular un hash"))?;

		let mut tx = self.ports.unit_of_work.begin().await?;
		let (account, owner) = self.with_both_emails(tx.as_mut(), sub, &email).await?;
		if account.email() == &email {
			return Err(EmailChangeError::Current);
		}
		let now = self.ports.clock.now();
		let usage = tx
			.verification_sends()
			.window(&email, window_start(now, SEND_WINDOW_SECS))
			.await?;
		if let LimitDecision::Limited { .. } = evaluate_sends(usage, now) {
			// La misma pantalla, sin enviar nada. Si era otro correo, sustituye
			// al que esperaba su código, con uno que nunca valdrá.
			let replaces = tx
				.email_changes()
				.find(sub)
				.await?
				.is_none_or(|pending| pending.new_email() != &email);
			if replaces {
				let change = EmailChange::issue(sub.clone(), email, code_hash, now);
				tx.email_changes().save(&change).await?;
				tx.commit().await?;
			}
			return Ok(());
		}
		let change = EmailChange::issue(sub.clone(), email.clone(), code_hash, now);
		tx.email_changes().save(&change).await?;
		let reservation = tx.verification_sends().reserve(&email, now).await?;
		tx.commit().await?;

		let taken = owner.is_some();
		let content = if taken {
			EmailContent::EmailTakenNotice
		} else {
			EmailContent::EmailChangeCode {
				code: SecretText::new(code.expose()),
			}
		};
		let message = EmailMessage {
			recipient: email,
			content,
		};
		if self.ports.mailer.send(message).await.is_ok() {
			self.activate(change, taken).await?;
			return Ok(());
		}
		let failed = self.failed_notice(sub, context);
		if self.release(reservation, failed.clone()).await.is_err() {
			record_best_effort(&self.ports.unit_of_work, failed).await;
		}
		Ok(())
	}

	/// El código enviado empieza a valer, si no se pidió otro mientras tanto. El
	/// de un correo ocupado no salió: se guarda igual, sin valor, para hacer el
	/// mismo trabajo (FR-026).
	async fn activate(&self, mut sent: EmailChange, taken: bool) -> Result<(), DomainError> {
		let mut tx = self.ports.unit_of_work.begin().await?;
		let current = tx.email_changes().find(sent.account_id()).await?;
		if current.is_some_and(|current| current.code_hash() == sent.code_hash()) {
			if !taken {
				sent.delivered();
			}
			tx.email_changes().save(&sent).await?;
			tx.commit().await?;
		}
		Ok(())
	}

	/// Otro código para el mismo correo; el anterior deja de valer.
	pub async fn resend_email_code(
		&self,
		sub: &AccountId,
		context: &RequestContext,
	) -> Result<(), EmailChangeError> {
		match self.pending_email(sub).await? {
			Some(email) => {
				self.request_email_change(sub, email.as_str(), context)
					.await
			}
			None => Ok(()),
		}
	}

	/// FR-025, FR-086, FR-101.
	pub async fn confirm_email_change(
		&self,
		sub: &AccountId,
		code: &str,
		context: &RequestContext,
	) -> Result<(), EmailConfirmationError> {
		let Some(email) = self.pending_email(sub).await? else {
			return Err(EmailConfirmationError::Rejected);
		};
		let mut tx = self.ports.unit_of_work.begin().await?;
		let (mut account, owner) = self.with_both_emails(tx.as_mut(), sub, &email).await?;
		// Leído otra vez con los candados: pudo sustituirse.
		let Some(mut change) = tx
			.email_changes()
			.find(sub)
			.await?
			.filter(|change| change.new_email() == &email)
		else {
			return Err(EmailConfirmationError::Rejected);
		};
		let matches = VerificationCode::is_well_formed(code)
			&& self
				.ports
				.hasher
				.verify(
					&CandidatePassword::for_verification(code),
					change.code_hash(),
				)
				.await
				.map_err(|_| DomainError::unavailable("no se pudo verificar el código"))?;
		let now = self.ports.clock.now();
		if change.submit(now, matches) == SubmitOutcome::Rejected {
			// El fallo se guarda: cuenta para el límite de 5.
			tx.email_changes().save(&change).await?;
			tx.commit().await?;
			return Err(EmailConfirmationError::Rejected);
		}
		tx.email_changes().delete(sub).await?;
		if owner.is_some() {
			tx.commit().await?;
			return Err(EmailConfirmationError::Taken);
		}
		let previous = account.email().clone();
		account
			.change_email(email, now)
			.map_err(|_| MyAccountError::NotActive)?;
		let events = account.pull_events();
		save(tx.as_mut(), &account, events, &by_themselves(sub), context).await?;
		tx.commit().await?;
		self.send(sub, previous, EmailContent::EmailChangedNotice, context)
			.await;
		Ok(())
	}

	/// FR-027, FR-029. El cierre de las sesiones (FR-028) lo hace
	/// `authentication` al recibir el evento.
	pub async fn change_password(
		&self,
		sub: &AccountId,
		password: &SecretText,
		context: &RequestContext,
	) -> Result<(), PasswordChangeError> {
		let candidate = match self
			.ports
			.validation
			.validate_password(password.expose())
			.await
		{
			Ok(candidate) => candidate,
			Err(PasswordValidationError::Rejected(rejection)) => return Err(rejection.into()),
			Err(PasswordValidationError::CheckUnavailable) => {
				return Err(DomainError::unavailable(
					"no se pudo comprobar si la contraseña está filtrada",
				)
				.into());
			}
		};
		// Lo caro, fuera de la transacción.
		let hash = self
			.ports
			.hasher
			.hash(&candidate)
			.await
			.map_err(|_| DomainError::unavailable("no se pudo calcular un hash"))?;
		let mut tx = self.ports.unit_of_work.begin().await?;
		let mut account = self.active(tx.as_mut(), sub).await?;
		account
			.change_password(hash, self.ports.clock.now())
			.map_err(|_| MyAccountError::NotActive)?;
		let events = account.pull_events();
		save(tx.as_mut(), &account, events, &by_themselves(sub), context).await?;
		tx.commit().await?;
		Ok(())
	}

	/// FR-030, FR-031. Devuelve cuándo se eliminarán los datos.
	pub async fn request_deletion(
		&self,
		sub: &AccountId,
		context: &RequestContext,
	) -> Result<Timestamp, OwnDeletionError> {
		let link = BrowserToken::generate().map_err(no_randomness)?;
		let mut tx = self.ports.unit_of_work.begin().await?;
		tx.accounts().lock_administrators().await?;
		let mut account = self.active(tx.as_mut(), sub).await?;
		if account.administrator_standing().is_active_administrator() {
			return Err(OwnDeletionError::Administrator);
		}
		account
			.request_deletion(Some(link.hash()), self.ports.clock.now())
			.map_err(|_| MyAccountError::NotActive)?;
		let events = account.pull_events();
		save(tx.as_mut(), &account, events, &by_themselves(sub), context).await?;
		tx.commit().await?;
		let due_at = account
			.deletion()
			.map(|deletion| deletion.due_at)
			.ok_or_else(|| DomainError::unavailable("el borrado quedó sin fecha"))?;
		let content = EmailContent::OwnDeletionNotice {
			due_at,
			link: SecretText::new(format!(
				"{}?token={}",
				self.ports.cancel_deletion_url,
				link.expose()
			)),
		};
		self.send(sub, account.email().clone(), content, context)
			.await;
		Ok(due_at)
	}

	/// ¿El enlace todavía sirve? Abrirlo no cancela nada (US-009).
	pub async fn can_cancel_deletion(&self, token: &str) -> Result<bool, DomainError> {
		let Some(link) = BrowserToken::parse(token) else {
			return Ok(false);
		};
		let now = self.ports.clock.now();
		let mut tx = self.ports.unit_of_work.begin().await?;
		Ok(tx
			.accounts()
			.find_by_cancel_link(&link.hash())
			.await?
			.is_some_and(|mut account| account.cancel_deletion(now).is_ok()))
	}

	/// FR-032, FR-033. `false` si el enlace caducó, ya se usó o no existe.
	pub async fn cancel_deletion(
		&self,
		token: &str,
		context: &RequestContext,
	) -> Result<bool, DomainError> {
		let Some(link) = BrowserToken::parse(token).map(|token| token.hash()) else {
			return Ok(false);
		};
		let mut tx = self.ports.unit_of_work.begin().await?;
		let Some(found) = tx.accounts().find_by_cancel_link(&link).await? else {
			return Ok(false);
		};
		tx.accounts().lock_email(found.email()).await?;
		// Leída otra vez con el candado: pudo cancelarse o eliminarse.
		let Some(mut account) = tx.accounts().find_by_cancel_link(&link).await? else {
			return Ok(false);
		};
		if account.cancel_deletion(self.ports.clock.now()).is_err() {
			return Ok(false);
		}
		let events = account.pull_events();
		let sub = account.id().clone();
		save(tx.as_mut(), &account, events, &by_themselves(&sub), context).await?;
		tx.commit().await?;
		Ok(true)
	}

	/// La cuenta activa y la otra que ocupa `email`, con los candados de los
	/// dos correos tomados en orden: dos cambios cruzados no se bloquean.
	async fn with_both_emails(
		&self,
		tx: &mut dyn Transaction,
		sub: &AccountId,
		email: &Email,
	) -> Result<(Account, Option<Account>), MyAccountError> {
		let current = tx
			.accounts()
			.find_by_id(sub)
			.await?
			.map(|account| account.email().clone())
			.ok_or(MyAccountError::NotActive)?;
		let mut emails = [&current, email];
		emails.sort_by(|a, b| a.as_str().cmp(b.as_str()));
		for each in emails {
			tx.accounts().lock_email(each).await?;
		}
		let account = tx
			.accounts()
			.find_by_id(sub)
			.await?
			.filter(|account| account.state() == AccountState::Active)
			// Otra pestaña cambió el correo antes de los candados.
			.filter(|account| account.email() == &current)
			.ok_or(MyAccountError::NotActive)?;
		let owner = tx
			.accounts()
			.find_by_email(email)
			.await?
			.filter(|owner| owner.id() != sub);
		Ok((account, owner))
	}

	/// Un aviso, tras confirmar. Si falla, la operación queda y el fallo se audita (FR-081, BR-032).
	async fn send(
		&self,
		sub: &AccountId,
		recipient: Email,
		content: EmailContent,
		context: &RequestContext,
	) {
		let message = EmailMessage { recipient, content };
		if self.ports.mailer.send(message).await.is_ok() {
			return;
		}
		let failed = self.failed_notice(sub, context);
		record_best_effort(&self.ports.unit_of_work, failed).await;
	}

	fn failed_notice(&self, sub: &AccountId, context: &RequestContext) -> AccountAuditEvent {
		AccountAuditEvent::of_account(
			AuditKind::AccountNoticeFailed,
			sub.clone(),
			by_themselves(sub),
			context,
			self.ports.clock.now(),
		)
	}

	/// El código que no salió no cuenta para el límite de envíos.
	async fn release(
		&self,
		reservation: SendReservation,
		failed: AccountAuditEvent,
	) -> Result<(), DomainError> {
		let mut tx = self.ports.unit_of_work.begin().await?;
		tx.verification_sends().release(reservation).await?;
		record(tx.as_mut(), failed).await?;
		tx.commit().await
	}
}
