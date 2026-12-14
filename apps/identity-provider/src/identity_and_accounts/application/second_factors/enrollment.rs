//! Inscripción, confirmación y listado de factores (FR-040, FR-041,
//! FR-089). El secreto TOTP solo sale de este contexto **una vez**, al
//! inscribirlo; después se guarda cifrado y nunca se devuelve.

use std::sync::Arc;

use super::{
	CodeOutcome, FactorsError, active_account, caller, corrupt_factor, entropy_failure,
	record_factor_events,
};
use crate::identity_and_accounts::application::ports::{Clock, SecretCipher, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountId, AuditActor, AuditKind, FactorKind, RequestContext, SecondFactor, SecretText,
	TotpSecret,
};

/// Secreto y URI de una inscripción TOTP. Se muestran una sola vez; `Debug`
/// redactado.
#[derive(Debug, Clone)]
pub struct TotpEnrollment {
	/// Secreto en base32, para escribirlo a mano en la aplicación.
	pub secret: SecretText,
	/// URI `otpauth://` para el código QR.
	pub provisioning_uri: SecretText,
}

/// Inscribe un TOTP: genera el secreto, lo guarda cifrado y **pendiente** y
/// lo devuelve una vez. Se activa al confirmarlo con [`ConfirmTotp`].
#[derive(Clone)]
pub struct EnrollTotp {
	clock: Arc<dyn Clock>,
	cipher: Arc<dyn SecretCipher>,
	unit_of_work: Arc<dyn UnitOfWork>,
	issuer: String,
}

impl EnrollTotp {
	pub fn new(
		clock: Arc<dyn Clock>,
		cipher: Arc<dyn SecretCipher>,
		unit_of_work: Arc<dyn UnitOfWork>,
		issuer: impl Into<String>,
	) -> Self {
		Self {
			clock,
			cipher,
			unit_of_work,
			issuer: issuer.into(),
		}
	}

	pub async fn execute(&self, account_id: &AccountId) -> Result<TotpEnrollment, FactorsError> {
		let secret = TotpSecret::generate().map_err(entropy_failure)?;
		// Falla cerrado sin clave antes de tocar el almacenamiento.
		let sealed = self.cipher.encrypt(account_id, &secret)?;

		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		let account = active_account(tx.as_mut(), account_id)
			.await?
			.ok_or(FactorsError::AccountNotActive)?;
		let existing = tx
			.second_factors()
			.find(account_id, FactorKind::Totp)
			.await?;
		if existing.is_some_and(|factor| factor.is_active()) {
			return Err(FactorsError::AlreadyEnrolled);
		}
		// Una inscripción pendiente anterior se sustituye por la nueva.
		let factor =
			SecondFactor::begin_totp_enrollment(account_id.clone(), sealed, self.clock.now());
		tx.second_factors().save(&factor).await?;
		tx.commit().await?;

		Ok(TotpEnrollment {
			provisioning_uri: secret.provisioning_uri(&self.issuer, account.email().as_str()),
			secret: secret.to_base32(),
		})
	}
}

/// Confirma la inscripción con un código válido del secreto recién
/// entregado (FR-089: ese código cuenta como ya aceptado).
#[derive(Clone)]
pub struct ConfirmTotp {
	clock: Arc<dyn Clock>,
	cipher: Arc<dyn SecretCipher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl ConfirmTotp {
	pub fn new(
		clock: Arc<dyn Clock>,
		cipher: Arc<dyn SecretCipher>,
		unit_of_work: Arc<dyn UnitOfWork>,
	) -> Self {
		Self {
			clock,
			cipher,
			unit_of_work,
		}
	}

	pub async fn execute(
		&self,
		account_id: &AccountId,
		code: &SecretText,
	) -> Result<CodeOutcome, FactorsError> {
		self.execute_with_context(account_id, code, &RequestContext::none())
			.await
	}

	/// Como [`ConfirmTotp::execute`]; la activación se audita y publica como
	/// `second_factor_confirmed` (actor: la propia persona) en la misma
	/// transacción.
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeOutcome, FactorsError> {
		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		active_account(tx.as_mut(), account_id)
			.await?
			.ok_or(FactorsError::AccountNotActive)?;
		let mut factor = tx
			.second_factors()
			.find(account_id, FactorKind::Totp)
			.await?
			.filter(|factor| !factor.is_active())
			.ok_or(FactorsError::NoPendingEnrollment)?;
		let sealed = factor.secret().ok_or_else(corrupt_factor)?;
		let secret = self.cipher.decrypt(account_id, sealed)?;

		let now = self.clock.now();
		let Some(step) = secret.accepted_step(code.expose(), now, None) else {
			return Ok(CodeOutcome::Rejected);
		};
		factor
			.confirm_totp(step, now)
			.map_err(|_| FactorsError::NoPendingEnrollment)?;
		tx.second_factors().save(&factor).await?;
		record_factor_events(
			tx.as_mut(),
			factor.pull_events(),
			AuditKind::SecondFactorConfirmed,
			&AuditActor::Account(account_id.clone()),
			context,
		)
		.await?;
		tx.commit().await?;
		Ok(CodeOutcome::Accepted)
	}
}

/// FR-041: guarda un TOTP que `authentication` ya generó y confirmó,
/// junto con el código usado en la inscripción. El código debe corresponder
/// al secreto dentro de la tolerancia (si no, no se guarda nada); su paso
/// queda como último aceptado (FR-089).
#[derive(Clone)]
pub struct StoreTotpFactor {
	clock: Arc<dyn Clock>,
	cipher: Arc<dyn SecretCipher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl StoreTotpFactor {
	pub fn new(
		clock: Arc<dyn Clock>,
		cipher: Arc<dyn SecretCipher>,
		unit_of_work: Arc<dyn UnitOfWork>,
	) -> Self {
		Self {
			clock,
			cipher,
			unit_of_work,
		}
	}

	pub async fn execute(
		&self,
		account_id: &AccountId,
		secret_base32: &SecretText,
		code: &SecretText,
	) -> Result<CodeOutcome, FactorsError> {
		self.execute_with_context(account_id, secret_base32, code, &RequestContext::none())
			.await
	}

	/// Como [`StoreTotpFactor::execute`]; el alta se audita y publica como
	/// `second_factor_enrolled` (actor `authentication`) en la misma
	/// transacción.
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		secret_base32: &SecretText,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeOutcome, FactorsError> {
		let secret = TotpSecret::from_base32(secret_base32.expose())
			.map_err(|_| FactorsError::InvalidSecret)?;
		let sealed = self.cipher.encrypt(account_id, &secret)?;
		let now = self.clock.now();
		let Some(step) = secret.accepted_step(code.expose(), now, None) else {
			return Ok(CodeOutcome::Rejected);
		};

		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		active_account(tx.as_mut(), account_id)
			.await?
			.ok_or(FactorsError::AccountNotActive)?;
		let existing = tx
			.second_factors()
			.find(account_id, FactorKind::Totp)
			.await?;
		if existing.is_some_and(|factor| factor.is_active()) {
			return Err(FactorsError::AlreadyEnrolled);
		}
		let mut factor = SecondFactor::store_totp(account_id.clone(), sealed, step, now);
		tx.second_factors().save(&factor).await?;
		record_factor_events(
			tx.as_mut(),
			factor.pull_events(),
			AuditKind::SecondFactorEnrolled,
			&caller(),
			context,
		)
		.await?;
		tx.commit().await?;
		Ok(CodeOutcome::Accepted)
	}
}

/// FR-041: guarda el factor de código por correo (sin secreto: lo genera y
/// comprueba `authentication`). Es idempotente.
#[derive(Clone)]
pub struct StoreEmailFactor {
	clock: Arc<dyn Clock>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl StoreEmailFactor {
	pub fn new(clock: Arc<dyn Clock>, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self {
			clock,
			unit_of_work,
		}
	}

	pub async fn execute(&self, account_id: &AccountId) -> Result<(), FactorsError> {
		self.execute_with_context(account_id, &RequestContext::none())
			.await
	}

	/// Como [`StoreEmailFactor::execute`]; el alta se audita y publica como
	/// `second_factor_enrolled` (actor `authentication`). Si el factor ya
	/// existía no hay hecho nuevo ni evento.
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		context: &RequestContext,
	) -> Result<(), FactorsError> {
		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		active_account(tx.as_mut(), account_id)
			.await?
			.ok_or(FactorsError::AccountNotActive)?;
		if tx
			.second_factors()
			.find(account_id, FactorKind::Email)
			.await?
			.is_some()
		{
			return Ok(());
		}
		let mut factor = SecondFactor::store_email(account_id.clone(), self.clock.now());
		tx.second_factors().save(&factor).await?;
		record_factor_events(
			tx.as_mut(),
			factor.pull_events(),
			AuditKind::SecondFactorEnrolled,
			&caller(),
			context,
		)
		.await?;
		tx.commit().await?;
		Ok(())
	}
}

/// FR-040: tipos de los factores **activos** de la cuenta; vacío si no tiene
/// (también para un `sub` desconocido: `authentication` ya conoce el `sub`).
/// Solo lee: no toma candados.
#[derive(Clone)]
pub struct ListSecondFactors {
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl ListSecondFactors {
	pub fn new(unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self { unit_of_work }
	}

	pub async fn execute(&self, account_id: &AccountId) -> Result<Vec<FactorKind>, FactorsError> {
		let mut tx = self.unit_of_work.begin().await?;
		let mut kinds: Vec<FactorKind> = tx
			.second_factors()
			.list(account_id)
			.await?
			.iter()
			.filter(|factor| factor.is_active())
			.map(SecondFactor::kind)
			.collect();
		drop(tx);
		kinds.sort_by_key(|kind| kind.as_str());
		Ok(kinds)
	}
}
