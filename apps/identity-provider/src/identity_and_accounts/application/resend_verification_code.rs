//! Caso de uso `ResendVerificationCode` (US-002: FR-007, FR-008, BR-004).
//!
//! La respuesta es siempre la misma pantalla (FR-008, BR-006): se envíe o no
//! el código, haya o no verificación para esa cookie. Solo un fallo de
//! almacenamiento se distingue (503).

use std::sync::Arc;

use super::ports::{Clock, EmailSender, PasswordHasher, UnitOfWork};
use super::verification_dispatch::VerificationDispatcher;
use crate::identity_and_accounts::domain::{
	AccountState, BrowserToken, LimitDecision, RegistrationVerification, RequestContext,
	SEND_WINDOW_SECS, VerificationCode, evaluate_sends, window_start,
};
use crate::shared_kernel::DomainError;

#[derive(Clone)]
pub struct ResendVerificationCode {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	unit_of_work: Arc<dyn UnitOfWork>,
	dispatcher: VerificationDispatcher,
}

impl ResendVerificationCode {
	pub fn new(
		clock: Arc<dyn Clock>,
		hasher: Arc<dyn PasswordHasher>,
		unit_of_work: Arc<dyn UnitOfWork>,
		email_sender: Arc<dyn EmailSender>,
	) -> Self {
		let dispatcher = VerificationDispatcher::new(
			Arc::clone(&unit_of_work),
			email_sender,
			Arc::clone(&clock),
		);
		Self {
			clock,
			hasher,
			dispatcher,
			unit_of_work,
		}
	}

	pub async fn execute(&self, browser_token: Option<&BrowserToken>) -> Result<(), DomainError> {
		self.execute_with_context(browser_token, &RequestContext::none())
			.await
	}

	/// Como [`ResendVerificationCode::execute`], con la IP y el navegador que
	/// van a la auditoría de los envíos (FR-074).
	pub async fn execute_with_context(
		&self,
		browser_token: Option<&BrowserToken>,
		context: &RequestContext,
	) -> Result<(), DomainError> {
		let now = self.clock.now();
		// El código y su hash se calculan siempre, antes de tocar la base, para
		// que el tiempo no revele si hay una verificación.
		let code = VerificationCode::generate()
			.map_err(|_| DomainError::unavailable("no se pudo obtener aleatoriedad"))?;
		let code_hash = self
			.hasher
			.hash(&code.as_candidate())
			.await
			.map_err(|_| DomainError::unavailable("no se pudo calcular un hash"))?;
		let Some(browser_token) = browser_token else {
			return Ok(());
		};
		let token_hash = browser_token.hash();

		let mut tx = self.unit_of_work.begin().await?;
		let Some(found) = tx
			.verifications()
			.find_by_browser_token(&token_hash)
			.await?
		else {
			return Ok(());
		};
		tx.accounts().lock_email(found.email()).await?;
		let Some(current) = tx
			.verifications()
			.find_by_browser_token(&token_hash)
			.await?
		else {
			return Ok(());
		};
		let pending = tx
			.accounts()
			.find_by_email(current.email())
			.await?
			.is_some_and(|account| {
				account.state() == AccountState::Pending && account.id() == current.account_id()
			});
		if !pending {
			return Ok(());
		}

		let email = current.email().clone();
		let usage = tx
			.verification_sends()
			.window(&email, window_start(now, SEND_WINDOW_SECS))
			.await?;
		if let LimitDecision::Limited { .. } = evaluate_sends(usage, now) {
			// FR-008: misma pantalla, sin enviar y sin cambiar nada.
			return Ok(());
		}

		// FR-007: el código nuevo sustituye al anterior (que deja de valer) y
		// reinicia los fallos; el token del navegador se conserva.
		tx.verifications()
			.save(&RegistrationVerification::issue(
				current.account_id().clone(),
				email.clone(),
				code_hash,
				token_hash,
				now,
			))
			.await?;
		let reservation = tx.verification_sends().reserve(&email, now).await?;
		tx.commit().await?;
		self.dispatcher
			.send_code(current.account_id(), &email, &code, reservation, context)
			.await;
		Ok(())
	}
}
