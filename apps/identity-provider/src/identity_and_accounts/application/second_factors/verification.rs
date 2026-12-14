//! Comprobación de códigos TOTP y de respaldo (FR-043, FR-044, FR-088,
//! FR-089; BR-029). La respuesta es solo «aceptado» o «rechazado»; el
//! secreto nunca sale.

use std::sync::Arc;

use super::{
	CodeOutcome, FactorsError, active_account, caller, corrupt_factor, record_factor_events,
};
use crate::identity_and_accounts::application::audit_trail::record;
use crate::identity_and_accounts::application::ports::{
	Clock, PasswordHasher, SecretCipher, Transaction, UnitOfWork,
};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AuditKind, BackupCodeValue, FactorKind, RequestContext,
	SecretText,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Auditoría y publicación de un resultado de TOTP en la transacción abierta
/// (actor `authentication`): `totp_verified` o `totp_rejected`.
async fn record_totp_outcome(
	tx: &mut dyn Transaction,
	kind: AuditKind,
	account_id: &AccountId,
	context: &RequestContext,
	at: Timestamp,
) -> Result<(), DomainError> {
	record(
		tx,
		AccountAuditEvent::of_account(kind, account_id.clone(), caller(), context, at),
	)
	.await
}

/// Confirma un rechazo: lo deja auditado y publicado y no cambia el
/// resultado si no se puede (no se niega ni se concede por la auditoría de un
/// rechazo; el código sigue sin valer).
async fn commit_rejection(
	mut tx: Box<dyn Transaction + '_>,
	account_id: &AccountId,
	context: &RequestContext,
	at: Timestamp,
) -> CodeOutcome {
	let audited = record_totp_outcome(
		tx.as_mut(),
		AuditKind::TotpRejected,
		account_id,
		context,
		at,
	)
	.await
	.is_ok();
	if !audited || tx.commit().await.is_err() {
		eprintln!("identity-and-accounts: no se pudo auditar un rechazo de factor");
	}
	CodeOutcome::Rejected
}

/// FR-088: ¿es válido este código TOTP? Con SHA-1, 6 dígitos, 30 s y ±1
/// paso. Un código aceptado queda marcado y no vuelve a valer (FR-089);
/// tampoco valen los de pasos anteriores al último aceptado.
#[derive(Clone)]
pub struct VerifyTotp {
	clock: Arc<dyn Clock>,
	cipher: Arc<dyn SecretCipher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl VerifyTotp {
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

	/// Como [`VerifyTotp::execute`], con la IP y el navegador de quien
	/// intenta entrar (los conoce `authentication`). Con una cuenta `activa`
	/// el resultado se audita y publica (`totp_verified` en la misma
	/// transacción que el paso aceptado; `totp_rejected` en una confirmación
	/// aparte que no cambia el rechazo si falla). Un `sub` que no es una
	/// cuenta activa no genera evento.
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeOutcome, FactorsError> {
		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		if active_account(tx.as_mut(), account_id).await?.is_none() {
			return Ok(CodeOutcome::Rejected);
		}
		let now = self.clock.now();
		let Some(mut factor) = tx
			.second_factors()
			.find(account_id, FactorKind::Totp)
			.await?
			.filter(|factor| factor.is_active())
		else {
			return Ok(commit_rejection(tx, account_id, context, now).await);
		};
		let sealed = factor.secret().ok_or_else(corrupt_factor)?;
		let secret = self.cipher.decrypt(account_id, sealed)?;

		let Some(step) = secret.accepted_step(code.expose(), now, factor.last_accepted_step())
		else {
			return Ok(commit_rejection(tx, account_id, context, now).await);
		};
		if factor.record_accepted_step(step).is_err() {
			return Ok(commit_rejection(tx, account_id, context, now).await);
		}
		tx.second_factors().save(&factor).await?;
		record_totp_outcome(
			tx.as_mut(),
			AuditKind::TotpVerified,
			account_id,
			context,
			now,
		)
		.await?;
		tx.commit().await?;
		Ok(CodeOutcome::Accepted)
	}
}

/// FR-043, FR-044: presenta un código de respaldo. Si es de la cuenta y no
/// se ha usado, queda marcado como usado y se confirma; dos presentaciones
/// simultáneas del mismo código solo aceptan una. Se comparan siempre los 10
/// hashes (Argon2id), sin cortar en el acierto, para que el trabajo no
/// dependa de cuál coincide.
#[derive(Clone)]
pub struct UseBackupCode {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl UseBackupCode {
	pub fn new(
		clock: Arc<dyn Clock>,
		hasher: Arc<dyn PasswordHasher>,
		unit_of_work: Arc<dyn UnitOfWork>,
	) -> Self {
		Self {
			clock,
			hasher,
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

	/// Como [`UseBackupCode::execute`]; el uso de un código se audita y
	/// publica como `backup_code_used` en la misma transacción que lo marca
	/// usado. Un rechazo no tiene literal de evento (decisión 13) y no se
	/// audita.
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeOutcome, FactorsError> {
		let Some(code) = BackupCodeValue::parse(code.expose()) else {
			return Ok(CodeOutcome::Rejected);
		};
		let candidate = code.as_candidate();

		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		if active_account(tx.as_mut(), account_id).await?.is_none() {
			return Ok(CodeOutcome::Rejected);
		}
		let Some(mut set) = tx.backup_codes().find(account_id).await? else {
			return Ok(CodeOutcome::Rejected);
		};

		let mut matched = None;
		for (slot, entry) in set.entries().iter().enumerate() {
			if self.hasher.verify(&candidate, entry.hash()).await? {
				matched = Some(slot);
			}
		}
		let Some(slot) = matched else {
			return Ok(CodeOutcome::Rejected);
		};
		// Un código ya usado sigue coincidiendo, pero no vale.
		if set.mark_used(slot, self.clock.now()).is_err() {
			return Ok(CodeOutcome::Rejected);
		}
		tx.backup_codes().save(&set).await?;
		record_factor_events(
			tx.as_mut(),
			set.pull_events(),
			AuditKind::SecondFactorEnrolled,
			&caller(),
			context,
		)
		.await?;
		tx.commit().await?;
		Ok(CodeOutcome::Accepted)
	}
}
