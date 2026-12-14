//! Caso de uso `RegisterAccount` (US-001, US-003: FR-002, FR-003, FR-009 a
//! FR-013, BR-005 a BR-007).
//!
//! Orden (diagrama de autorregistro de la SPEC): límite por IP → validación
//! de datos y términos → candado del correo → alta, reemplazo o aviso →
//! envío del código **tras confirmar**. La respuesta es la misma exista o no
//! el correo (BR-006): también la cookie, que en el caso de una cuenta
//! existente se emite con un token que no corresponde a nada. El hash de la
//! contraseña y del código se calculan siempre y **antes** de tomar el
//! candado, para que el tiempo de respuesta no dependa de si el correo ya
//! existe.

use std::sync::Arc;

use thiserror::Error;

use super::audit_trail::record;
use super::ports::{Clock, EmailSender, PasswordHashError, PasswordHasher, UnitOfWork};
use super::validate_account_data::{PasswordValidationError, ValidateAccountData};
use super::verification_dispatch::VerificationDispatcher;
use crate::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountAuditEvent, AccountEvent, AccountId, AuditActor, AuditKind,
	BrowserToken, CandidatePassword, Email, LimitDecision, PasswordHash, PasswordRejection,
	Profile, ProfileValidationError, RawProfile, RegistrationVerification, RequestContext,
	SecretText, SendReservation, SourceIp, TermsAcceptance, VerificationCode, evaluate_ip,
	evaluate_sends, window_start,
};
use crate::identity_and_accounts::domain::{IP_WINDOW_SECS, SEND_WINDOW_SECS};
use crate::shared_kernel::{DomainError, Timestamp};

/// Versión vigente de los términos y de la política de datos (BR-015). En
/// T-02 es configuración del caso de uso; la gestión de versiones llega con
/// US-016.
pub const DEFAULT_TERMS_VERSION: &str = "2026-12";

#[derive(Debug, Clone)]
pub struct RegistrationPolicy {
	pub terms_version: String,
}

impl Default for RegistrationPolicy {
	fn default() -> Self {
		Self {
			terms_version: DEFAULT_TERMS_VERSION.to_owned(),
		}
	}
}

/// Solicitud de autorregistro (datos sin validar).
#[derive(Debug)]
pub struct RegisterCommand {
	pub profile: RawProfile,
	pub password: SecretText,
	pub accept_terms: bool,
	pub ip: SourceIp,
}

/// Alta aceptada. El token va en la cookie del navegador; **siempre** se
/// devuelve uno, exista o no la cuenta (BR-006).
#[derive(Debug)]
pub struct RegistrationAccepted {
	pub browser_token: BrowserToken,
}

/// Qué datos incumplen las reglas (FR-013, FR-014, FR-016).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegistrationRejection {
	pub terms_not_accepted: bool,
	pub profile: Option<ProfileValidationError>,
	pub password: Option<PasswordRejection>,
	pub alias_taken: bool,
}

impl RegistrationRejection {
	fn is_empty(&self) -> bool {
		!self.terms_not_accepted
			&& self.profile.is_none()
			&& self.password.is_none()
			&& !self.alias_taken
	}
}

#[derive(Debug, Error)]
pub enum RegisterError {
	/// Más de 10 autorregistros por hora desde la IP (FR-012).
	#[error("demasiados autorregistros desde esta IP")]
	RateLimited { retry_after_secs: u64 },
	#[error("el alta incumple las reglas de validación")]
	Invalid(RegistrationRejection),
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

/// Qué enviar tras confirmar.
enum Delivery {
	Code {
		account_id: AccountId,
		email: Email,
		code: VerificationCode,
		/// `None` si el límite de 3 envíos por 15 minutos lo impide (FR-008).
		reservation: Option<SendReservation>,
	},
	Notice {
		account_id: AccountId,
		email: Email,
	},
}

#[derive(Clone)]
pub struct RegisterAccount {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	validator: ValidateAccountData,
	unit_of_work: Arc<dyn UnitOfWork>,
	dispatcher: VerificationDispatcher,
	policy: RegistrationPolicy,
}

impl RegisterAccount {
	pub fn new(
		clock: Arc<dyn Clock>,
		hasher: Arc<dyn PasswordHasher>,
		validator: ValidateAccountData,
		unit_of_work: Arc<dyn UnitOfWork>,
		email_sender: Arc<dyn EmailSender>,
		policy: RegistrationPolicy,
	) -> Self {
		let dispatcher = VerificationDispatcher::new(
			Arc::clone(&unit_of_work),
			email_sender,
			Arc::clone(&clock),
		);
		Self {
			clock,
			hasher,
			validator,
			dispatcher,
			unit_of_work,
			policy,
		}
	}

	/// Como [`RegisterAccount::execute_with_context`] con la IP del comando y
	/// sin navegador.
	pub async fn execute(
		&self,
		command: RegisterCommand,
	) -> Result<RegistrationAccepted, RegisterError> {
		let context = RequestContext::none().with_ip(command.ip);
		self.execute_with_context(command, &context).await
	}

	/// Autorregistro con la IP y el navegador que van a la auditoría
	/// (FR-074). El límite por IP usa siempre `command.ip`.
	pub async fn execute_with_context(
		&self,
		command: RegisterCommand,
		context: &RequestContext,
	) -> Result<RegistrationAccepted, RegisterError> {
		let now = self.clock.now();
		self.take_ip_slot(&command.ip, now).await?;

		let (profile, password) = self.validate(&command).await?;

		// Trabajo caro y aleatoriedad antes del candado y siempre, exista o no
		// la cuenta.
		let password_hash = self.hasher.hash(&password).await.map_err(unavailable)?;
		let code = VerificationCode::generate().map_err(random_failure)?;
		let code_hash = self
			.hasher
			.hash(&code.as_candidate())
			.await
			.map_err(unavailable)?;
		let browser_token = BrowserToken::generate().map_err(random_failure)?;

		let delivery = self
			.persist(
				profile,
				password_hash,
				code,
				code_hash,
				&browser_token,
				context,
				now,
			)
			.await?;
		match delivery {
			Delivery::Code {
				account_id,
				email,
				code,
				reservation: Some(reservation),
			} => {
				self.dispatcher
					.send_code(&account_id, &email, &code, reservation, context)
					.await;
			}
			Delivery::Code { .. } => {}
			Delivery::Notice { account_id, email } => {
				self.dispatcher
					.send_existing_account_notice(&account_id, &email, context)
					.await;
			}
		}
		Ok(RegistrationAccepted { browser_token })
	}

	/// FR-012: cuenta el intento si la IP no superó el máximo; si lo superó,
	/// no cambia nada. Es una transacción propia que se confirma antes de
	/// seguir: los intentos con datos inválidos también cuentan.
	async fn take_ip_slot(&self, ip: &SourceIp, now: Timestamp) -> Result<(), RegisterError> {
		let mut tx = self.unit_of_work.begin().await?;
		let usage = tx
			.registration_attempts()
			.lock_window(ip, window_start(now, IP_WINDOW_SECS))
			.await?;
		if let LimitDecision::Limited { retry_after_secs } = evaluate_ip(usage, now) {
			return Err(RegisterError::RateLimited { retry_after_secs });
		}
		tx.registration_attempts().record(ip, now).await?;
		tx.commit().await?;
		Ok(())
	}

	/// Valida términos, perfil y contraseña a la vez y devuelve todos los
	/// campos inválidos (FR-014).
	async fn validate(
		&self,
		command: &RegisterCommand,
	) -> Result<(Profile, CandidatePassword), RegisterError> {
		let mut rejection = RegistrationRejection {
			terms_not_accepted: !command.accept_terms,
			..RegistrationRejection::default()
		};
		let profile = match self.validator.validate_profile(&command.profile) {
			Ok(profile) => Some(profile),
			Err(error) => {
				rejection.profile = Some(error);
				None
			}
		};
		let password = match self
			.validator
			.validate_password(command.password.expose())
			.await
		{
			Ok(password) => Some(password),
			Err(PasswordValidationError::Rejected(error)) => {
				rejection.password = Some(error);
				None
			}
			Err(PasswordValidationError::CheckUnavailable) => {
				return Err(RegisterError::Unavailable(DomainError::unavailable(
					"no se pudo comprobar la contraseña",
				)));
			}
		};
		match (profile, password) {
			(Some(profile), Some(password)) if rejection.is_empty() => Ok((profile, password)),
			_ => Err(RegisterError::Invalid(rejection)),
		}
	}

	// Cada argumento es un dato distinto de la misma transacción de alta.
	#[allow(clippy::too_many_arguments)]
	async fn persist(
		&self,
		profile: Profile,
		password_hash: PasswordHash,
		code: VerificationCode,
		code_hash: PasswordHash,
		browser_token: &BrowserToken,
		context: &RequestContext,
		now: Timestamp,
	) -> Result<Delivery, RegisterError> {
		let mut tx = self.unit_of_work.begin().await?;
		let email = profile.email().clone();
		tx.accounts().lock_email(&email).await?;
		let existing = tx.accounts().find_by_email(&email).await?;
		let replaced_id = existing
			.as_ref()
			.filter(|account| account.is_replaceable_pending())
			.map(|account| account.id().clone());

		// FR-016. Para que la respuesta no dependa de si el correo existe, solo
		// se excluye la pendiente que este alta va a reemplazar (su alias
		// queda libre, US-003).
		if let Some(alias) = profile.alias()
			&& tx
				.accounts()
				.alias_taken(alias, replaced_id.as_ref())
				.await?
		{
			return Err(RegisterError::Invalid(RegistrationRejection {
				alias_taken: true,
				..RegistrationRejection::default()
			}));
		}

		let terms = TermsAcceptance::new(self.policy.terms_version.clone(), now);
		let mut account = match existing {
			// FR-009, FR-010: cuenta existente; no se cambia nada.
			Some(account) if replaced_id.is_none() => {
				return Ok(Delivery::Notice {
					account_id: account.id().clone(),
					email: account.email().clone(),
				});
			}
			// FR-011: reemplazo completo de la pendiente por autorregistro.
			Some(mut account) => {
				account
					.replace_registration(profile, password_hash, terms, now)
					.map_err(|_| DomainError::conflict("la cuenta ya no es reemplazable"))?;
				account
			}
			None => Account::register(
				AccountId::generate().map_err(random_failure)?,
				profile,
				password_hash,
				terms,
				now,
			),
		};
		match tx.accounts().save(&account).await {
			Ok(()) => {}
			Err(DomainError::Conflict { detail }) if detail == ALIAS_CONFLICT => {
				return Err(RegisterError::Invalid(RegistrationRejection {
					alias_taken: true,
					..RegistrationRejection::default()
				}));
			}
			Err(other) => return Err(other.into()),
		}
		// FR-073, FR-107: el alta (o el reemplazo de la pendiente) queda en la
		// auditoría local y en el outbox, en esta misma transacción. Es la
		// propia persona quien actúa.
		for event in account.pull_events() {
			if let AccountEvent::Registered { account_id, at }
			| AccountEvent::RegistrationReplaced { account_id, at } = event
			{
				record(
					tx.as_mut(),
					AccountAuditEvent::of_account(
						AuditKind::AccountRegistered,
						account_id.clone(),
						AuditActor::Account(account_id),
						context,
						at,
					),
				)
				.await?;
			}
		}

		// La verificación nueva sustituye a la anterior: sus códigos y su
		// token dejan de valer (FR-011).
		tx.verifications()
			.save(&RegistrationVerification::issue(
				account.id().clone(),
				email.clone(),
				code_hash,
				browser_token.hash(),
				now,
			))
			.await?;

		let usage = tx
			.verification_sends()
			.window(&email, window_start(now, SEND_WINDOW_SECS))
			.await?;
		let reservation = match evaluate_sends(usage, now) {
			LimitDecision::Allowed => Some(tx.verification_sends().reserve(&email, now).await?),
			LimitDecision::Limited { .. } => None,
		};
		tx.commit().await?;
		Ok(Delivery::Code {
			account_id: account.id().clone(),
			email,
			code,
			reservation,
		})
	}
}

fn unavailable(_: PasswordHashError) -> RegisterError {
	RegisterError::Unavailable(DomainError::unavailable("no se pudo calcular un hash"))
}

fn random_failure(_: getrandom::Error) -> RegisterError {
	RegisterError::Unavailable(DomainError::unavailable(
		"no se pudo obtener aleatoriedad del sistema",
	))
}
