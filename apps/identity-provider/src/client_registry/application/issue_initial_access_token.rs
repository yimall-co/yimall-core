//! Caso de uso: el administrador emite un initial access token (FR-071,
//! FR-072).

use std::sync::Arc;

use super::admin_error::AdminError;
use super::ports::{
	AdminAuthenticator, Clock, DomainEvent, EventPublisher, InitialAccessTokenValue,
	SecretGenerator, SecretHasher, UnitOfWork,
};
use super::support::{publish_after_commit, record_audit};
use crate::client_registry::domain::{InitialAccessToken, InitialAccessTokenId};
use crate::shared_kernel::{DomainError, Timestamp};

/// Intentos de generar un id y un valor que no choquen con un token
/// existente (D-33). Con valores aleatorios un choque es casi imposible; el
/// reintento protege de un generador defectuoso sin entrar en un bucle.
const ISSUE_ATTEMPTS: usize = 3;

/// Respuesta de la emisión: el valor en claro se entrega una sola vez
/// (NFR-009: el registro solo guarda su hash). `Debug` no lo imprime.
#[derive(Debug)]
pub struct IssuedInitialAccessToken {
	id: InitialAccessTokenId,
	value: InitialAccessTokenValue,
	expires_at: Timestamp,
}

impl IssuedInitialAccessToken {
	/// Identificador del token, el que usa la auditoría y la revocación.
	pub fn id(&self) -> &InitialAccessTokenId {
		&self.id
	}

	/// Valor en claro; solo se entrega ahora (FR-071).
	pub fn value(&self) -> &InitialAccessTokenValue {
		&self.value
	}

	/// Emisión + 24 horas (FR-072, BR-004).
	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}
}

/// Emite un initial access token de un solo uso (FR-070…FR-072, BR-004).
///
/// Primero autentica al administrador: si falla, no abre ninguna
/// transacción. Guarda solo el hash (NFR-009), audita la emisión dentro de
/// la transacción y publica el evento tras confirmarla.
pub struct IssueInitialAccessToken {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
	generator: Arc<dyn SecretGenerator>,
	clock: Arc<dyn Clock>,
	publisher: Arc<dyn EventPublisher>,
}

impl IssueInitialAccessToken {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		hasher: Arc<dyn SecretHasher>,
		generator: Arc<dyn SecretGenerator>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			authenticator,
			uow,
			hasher,
			generator,
			clock,
			publisher,
		}
	}

	/// `authorization_header` es el valor crudo de la cabecera de la
	/// solicitud (FR-070).
	pub async fn handle(
		&self,
		authorization_header: Option<&str>,
	) -> Result<IssuedInitialAccessToken, AdminError> {
		self.authenticator
			.authenticate(authorization_header)
			.await?;
		for _ in 0..ISSUE_ATTEMPTS {
			if let Some(issued) = self.try_issue().await? {
				return Ok(issued);
			}
		}
		Err(AdminError::Unavailable(
			"no se pudo generar un initial access token único".to_owned(),
		))
	}

	/// Un intento: `None` si el id o el hash ya existían (se reintenta).
	async fn try_issue(&self) -> Result<Option<IssuedInitialAccessToken>, DomainError> {
		let value = self.generator.initial_access_token()?;
		let id = self.generator.initial_access_token_id()?;
		let hash = self.hasher.hash_token(value.expose())?;

		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		let mut token = InitialAccessToken::issue(id, hash, now);
		let events: Vec<DomainEvent> = token
			.pull_events()
			.into_iter()
			.map(DomainEvent::from)
			.collect();
		match tx.initial_access_tokens().insert(&token).await {
			Ok(()) => {}
			Err(DomainError::Conflict { .. }) => return Ok(None),
			Err(error) => return Err(error),
		}
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(Some(IssuedInitialAccessToken {
			id: token.id().clone(),
			value,
			expires_at: token.expires_at(),
		}))
	}
}
