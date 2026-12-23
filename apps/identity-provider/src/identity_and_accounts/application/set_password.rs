//! Caso de uso `SetPassword` (US-011: FR-039; US-004: FR-029, FR-082; BR-010
//! y BR-013 de las SPEC, BR-026, FR-073, FR-107): guardar la contraseña nueva
//! de una cuenta que `authentication` ya verificó en la recuperación
//! (FR-066 de `authentication`).
//!
//! Este caso de uso **no** cierra sesiones (FR-067 es de `authentication`),
//! no envía avisos (FR-075) ni sabe de códigos de recuperación: solo valida
//! la contraseña con la política y la lista de filtradas vigentes, la hashea
//! con el hasher del contexto (Argon2id) y reemplaza el hash.
//!
//! # Orden
//!
//! 1. Se lee la cuenta (sin candado). Si no existe o no puede recuperarse
//!    ([`AccountState::can_recover_password`]) responde `NotEligible` sin
//!    juzgar la contraseña: una cuenta no elegible no aprende nada de la
//!    política.
//! 2. Se valida la contraseña (política, después filtradas, FR-029/FR-082) y
//!    se hashea, **fuera** de la transacción (es lo caro).
//! 3. Transacción de escritura: candado del correo (como todo escritor de
//!    cuentas), nueva lectura, nueva comprobación de elegibilidad, cambio del
//!    hash y, en la **misma** transacción, auditoría local y evento del
//!    *outbox* `password_reset` (BR-033). Si algo falla no queda nada.
//!
//! La auditoría es del contexto que llama (`authentication`): la persona no
//! actúa desde una sesión de la cuenta.

use std::sync::Arc;

use super::audit_trail::record;
use super::ports::{Clock, PasswordHasher, UnitOfWork};
use super::validate_account_data::{PasswordValidationError, ValidateAccountData};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountEvent, AccountId, AuditActor, AuditKind, PasswordRejection,
	PasswordRule, RequestContext, SecretText,
};
use crate::shared_kernel::DomainError;

/// Contexto que llama a este caso de uso: el actor del evento (FR-105).
const CALLER: &str = "authentication";

/// Resultado de guardar una contraseña nueva. Un fallo del almacenamiento, del
/// hasher o de la comprobación de filtradas **no** es un resultado: es `Err`
/// (`DomainError::Unavailable`), y no se guarda nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetPasswordOutcome {
	/// La contraseña se reemplazó, con su auditoría y su evento.
	Changed,
	/// Incumple la política (BR-010): se indican **todas** las reglas.
	PolicyViolation(PasswordRejection),
	/// Está en la lista de contraseñas filtradas (FR-063).
	LeakedPassword,
	/// La cuenta no existe o no admite una contraseña nueva por recuperación.
	NotEligible,
}

#[derive(Clone)]
pub struct SetPassword {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	validation: ValidateAccountData,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl SetPassword {
	pub fn new(
		clock: Arc<dyn Clock>,
		hasher: Arc<dyn PasswordHasher>,
		validation: ValidateAccountData,
		unit_of_work: Arc<dyn UnitOfWork>,
	) -> Self {
		Self {
			clock,
			hasher,
			validation,
			unit_of_work,
		}
	}

	pub async fn execute(
		&self,
		sub: &AccountId,
		password: &SecretText,
	) -> Result<SetPasswordOutcome, DomainError> {
		self.execute_with_context(sub, password, &RequestContext::none())
			.await
	}

	/// Como [`SetPassword::execute`], con la IP y el navegador de quien
	/// recupera (los conoce `authentication`): van a la auditoría y al evento.
	pub async fn execute_with_context(
		&self,
		sub: &AccountId,
		password: &SecretText,
		context: &RequestContext,
	) -> Result<SetPasswordOutcome, DomainError> {
		if !self.is_eligible(sub).await? {
			return Ok(SetPasswordOutcome::NotEligible);
		}

		let candidate = match self.validation.validate_password(password.expose()).await {
			Ok(candidate) => candidate,
			Err(PasswordValidationError::Rejected(rejection)) => {
				return Ok(if rejection.has(PasswordRule::Leaked) {
					SetPasswordOutcome::LeakedPassword
				} else {
					SetPasswordOutcome::PolicyViolation(rejection)
				});
			}
			Err(PasswordValidationError::CheckUnavailable) => {
				return Err(DomainError::unavailable(
					"no se pudo comprobar si la contraseña está filtrada",
				));
			}
		};
		let new_hash = self.hasher.hash(&candidate).await.map_err(|_| {
			DomainError::unavailable("no se pudo calcular el hash de la contraseña")
		})?;

		// Escritura: candado del correo primero, como todo escritor de cuentas.
		let mut tx = self.unit_of_work.begin().await?;
		let Some(email) = tx
			.accounts()
			.find_by_id(sub)
			.await?
			.map(|account| account.email().clone())
		else {
			return Ok(SetPasswordOutcome::NotEligible);
		};
		tx.accounts().lock_email(&email).await?;
		let Some(mut account) = tx.accounts().find_by_id(sub).await? else {
			return Ok(SetPasswordOutcome::NotEligible);
		};
		if account.reset_password(new_hash, self.clock.now()).is_err() {
			return Ok(SetPasswordOutcome::NotEligible);
		}
		// Los eventos se extraen antes de guardar: el almacenamiento en memoria
		// conserva la copia que recibe y un evento pendiente se repetiría en el
		// siguiente cambio.
		let events = account.pull_events();
		tx.accounts().save(&account).await?;
		// FR-073, FR-107: la auditoría y el evento van con el cambio.
		for event in events {
			if let AccountEvent::PasswordReset { account_id, at } = event {
				record(
					tx.as_mut(),
					AccountAuditEvent::of_account(
						AuditKind::PasswordReset,
						account_id,
						AuditActor::Context(CALLER.to_owned()),
						context,
						at,
					),
				)
				.await?;
			}
		}
		tx.commit().await?;
		Ok(SetPasswordOutcome::Changed)
	}

	/// Lectura previa sin candado: ¿existe y puede recuperarse?
	async fn is_eligible(&self, sub: &AccountId) -> Result<bool, DomainError> {
		let mut tx = self.unit_of_work.begin().await?;
		let found = tx.accounts().find_by_id(sub).await?;
		drop(tx);
		Ok(found.is_some_and(|account| account.state().can_recover_password()))
	}
}
