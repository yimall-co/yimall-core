//! Caso de uso: el administrador revoca un initial access token sin usar
//! (FR-090).

use std::fmt;
use std::sync::Arc;

use super::ports::{AdminAuthenticator, Clock, DomainEvent, EventPublisher, UnitOfWork};
use super::support::{Redacted, publish_after_commit, record_audit};
use crate::client_registry::domain::{Actor, InitialAccessTokenId};
use crate::shared_kernel::DomainError;

/// Revocación pedida por el administrador.
#[derive(Clone, Copy)]
pub struct RevokeInitialAccessTokenCommand<'a> {
	/// Cabecera `Authorization` de la solicitud, si la hay (FR-070).
	pub authorization_header: Option<&'a str>,
	/// Identificador del token (no su valor), sin validar: uno mal formado se
	/// trata como inexistente (D-11).
	pub token_id: &'a str,
}

impl fmt::Debug for RevokeInitialAccessTokenCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("RevokeInitialAccessTokenCommand")
			.field(
				"authorization_header",
				&self.authorization_header.map(|_| Redacted),
			)
			.field("token_id", &self.token_id)
			.finish()
	}
}

/// Invalida un initial access token sin usar (FR-090, BR-004).
///
/// Inexistente → `NotFound` (D-11); usado, expirado o ya revocado →
/// `Conflict` (D-14).
pub struct RevokeInitialAccessToken {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	publisher: Arc<dyn EventPublisher>,
}

impl RevokeInitialAccessToken {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			authenticator,
			uow,
			clock,
			publisher,
		}
	}

	pub async fn handle(
		&self,
		command: RevokeInitialAccessTokenCommand<'_>,
	) -> Result<(), DomainError> {
		self.authenticator
			.authenticate(command.authorization_header)?;
		let not_found = || DomainError::not_found("el initial access token no existe");
		let id = InitialAccessTokenId::parse(command.token_id).map_err(|_| not_found())?;

		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		let mut token = tx
			.initial_access_tokens()
			.get(&id)
			.await?
			.ok_or_else(not_found)?;
		token.revoke(now, Actor::Administrator)?;
		let events: Vec<DomainEvent> = token
			.pull_events()
			.into_iter()
			.map(DomainEvent::from)
			.collect();
		tx.initial_access_tokens().save(&token).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(())
	}
}
