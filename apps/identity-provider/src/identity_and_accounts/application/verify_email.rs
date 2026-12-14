//! Caso de uso `VerifyEmail` (US-002: FR-004 a FR-006, BR-004, BR-005).
//!
//! La verificación se localiza por el token del navegador (cookie): sin
//! cookie, o con la de otro navegador, no hay verificación que probar y el
//! rechazo es el mismo que el de un código incorrecto (FR-005, FR-006). Un
//! fallo se **confirma** (suma al límite de 5); no se deshace.

use std::sync::Arc;

use thiserror::Error;

use super::audit_trail::record;
use super::ports::{Clock, PasswordHasher, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountEvent, AccountState, AuditActor, AuditKind, BrowserToken,
	CandidatePassword, PasswordHash, RequestContext, SubmitOutcome, VerificationCode,
};
use crate::shared_kernel::DomainError;

/// El mismo rechazo para todo (FR-006): incorrecto, caducado, usado,
/// invalidado, sin cookie o de otro navegador.
#[derive(Debug, Error)]
pub enum VerifyError {
	#[error("el código no es válido")]
	Rejected,
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

#[derive(Clone)]
pub struct VerifyEmail {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl VerifyEmail {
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
		browser_token: Option<&BrowserToken>,
		code: &str,
	) -> Result<(), VerifyError> {
		self.execute_with_context(browser_token, code, &RequestContext::none())
			.await
	}

	/// Como [`VerifyEmail::execute`], con la IP y el navegador que van a la
	/// auditoría (FR-074).
	pub async fn execute_with_context(
		&self,
		browser_token: Option<&BrowserToken>,
		code: &str,
		context: &RequestContext,
	) -> Result<(), VerifyError> {
		let Some(browser_token) = browser_token else {
			self.spend_verification_time().await;
			return Err(VerifyError::Rejected);
		};
		let token_hash = browser_token.hash();
		let now = self.clock.now();
		let mut tx = self.unit_of_work.begin().await?;

		// Se localiza sin candado para saber el correo y tomar el candado
		// antes que ninguna fila (mismo orden que el alta y el reenvío).
		let Some(found) = tx
			.verifications()
			.find_by_browser_token(&token_hash)
			.await?
		else {
			drop(tx);
			self.spend_verification_time().await;
			return Err(VerifyError::Rejected);
		};
		tx.accounts().lock_email(found.email()).await?;
		let Some(mut verification) = tx
			.verifications()
			.find_by_browser_token(&token_hash)
			.await?
		else {
			drop(tx);
			self.spend_verification_time().await;
			return Err(VerifyError::Rejected);
		};
		if !verification.matches_browser(&token_hash) {
			return Err(VerifyError::Rejected);
		}

		// Siempre se compara el hash (también con un código mal formado o
		// una verificación inutilizable) para igualar tiempos.
		let code_matches = if VerificationCode::is_well_formed(code) {
			let candidate = CandidatePassword::for_verification(code);
			self.hasher
				.verify(&candidate, verification.code_hash())
				.await
				.map_err(|_| DomainError::unavailable("no se pudo verificar el código"))?
		} else {
			self.spend_verification_time().await;
			false
		};

		let account = tx.accounts().find_by_email(verification.email()).await?;
		let outcome = verification.submit(now, code_matches);
		tx.verifications().save(&verification).await?;
		match (outcome, account) {
			(SubmitOutcome::Accepted, Some(mut account))
				if account.state() == AccountState::Pending
					&& account.id() == verification.account_id() =>
			{
				account
					.verify_email(now)
					.map_err(|_| DomainError::conflict("la cuenta ya no está pendiente"))?;
				tx.accounts().save(&account).await?;
				// FR-073, FR-107: la verificación queda auditada y publicada en
				// la misma transacción que el cambio de estado.
				for event in account.pull_events() {
					if let AccountEvent::EmailVerified { account_id, at } = event {
						record(
							tx.as_mut(),
							AccountAuditEvent::of_account(
								AuditKind::EmailVerified,
								account_id.clone(),
								AuditActor::Account(account_id),
								context,
								at,
							),
						)
						.await?;
					}
				}
				tx.commit().await?;
				Ok(())
			}
			// Rechazado, o aceptado sobre una cuenta que ya no está pendiente
			// (no debería ocurrir): se confirma el conteo de fallos y se
			// rechaza igual.
			_ => {
				tx.commit().await?;
				Err(VerifyError::Rejected)
			}
		}
	}

	/// Gasta el tiempo de un hash para que el camino «no hay verificación»
	/// no sea distinguible por tiempo del de un código incorrecto.
	async fn spend_verification_time(&self) {
		let dummy = CandidatePassword::for_verification("000000");
		let _: Result<PasswordHash, _> = self.hasher.hash(&dummy).await;
	}
}
