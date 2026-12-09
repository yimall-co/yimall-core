//! Caso de uso: actualizar el propio registro (RFC 7592, sección 2.2).

use std::fmt;
use std::sync::Arc;

use super::config::RegistryConfig;
use super::dto::{ClientInformation, RegistrationRequest};
use super::ports::{
	Clock, DomainEvent, EventPublisher, JwksFetcher, SecretGenerator, SecretHasher, UnitOfWork,
};
use super::support::{
	Redacted, authorize_client, bearer_hash, publish_after_commit, record_audit, verify_jwks_uri,
};
use crate::client_registry::domain::{
	Actor, Client, ClientMetadata, ClientMetadataDraft, ClientSecretHash, ValidationContext,
};
use crate::shared_kernel::DomainError;

/// Actualización desde el endpoint de configuración del cliente.
#[derive(Clone, Copy)]
pub struct UpdateClientConfigurationCommand<'a> {
	/// `client_id` de la ruta, sin validar (FR-067).
	pub client_id: &'a str,
	/// Registration access token presentado, si lo hay.
	pub bearer_token: Option<&'a str>,
	/// Cuerpo JSON sin interpretar: los metadatos completos (FR-057).
	pub body: &'a [u8],
}

/// El token Bearer y el cuerpo (que puede llevar un `client_secret`) no se
/// imprimen (NFR-003).
impl fmt::Debug for UpdateClientConfigurationCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("UpdateClientConfigurationCommand")
			.field("client_id", &self.client_id)
			.field("bearer_token", &self.bearer_token.map(|_| Redacted))
			.field("body_len", &self.body.len())
			.finish()
	}
}

/// Reemplaza todos los metadatos del cliente (FR-057) con las mismas
/// validaciones del registro (FR-058) y rota su registration access token
/// (FR-061, BR-008).
///
/// Orden (D-37):
/// 1. Lectura: autorizar con el token (401/403) antes de mirar el cuerpo.
/// 2. Interpretar el cuerpo, comprobar `client_id` (FR-059) y `client_secret`
///    (FR-060) y validar los metadatos con el origen y el nivel de confianza
///    del cliente (FR-040, FR-037).
/// 3. Consultar el `jwks_uri`, solo tras autorizar (FR-092).
/// 4. Transacción final **autoritativa**: vuelve a autorizar (de dos PUT
///    concurrentes con el mismo token solo gana uno) y a validar, aplica el
///    cambio y lo audita. Los eventos se publican tras confirmarla.
pub struct UpdateClientConfiguration {
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
	generator: Arc<dyn SecretGenerator>,
	clock: Arc<dyn Clock>,
	jwks_fetcher: Arc<dyn JwksFetcher>,
	publisher: Arc<dyn EventPublisher>,
	config: Arc<RegistryConfig>,
}

impl UpdateClientConfiguration {
	pub fn new(
		uow: Arc<dyn UnitOfWork>,
		hasher: Arc<dyn SecretHasher>,
		generator: Arc<dyn SecretGenerator>,
		clock: Arc<dyn Clock>,
		jwks_fetcher: Arc<dyn JwksFetcher>,
		publisher: Arc<dyn EventPublisher>,
		config: Arc<RegistryConfig>,
	) -> Self {
		Self {
			uow,
			hasher,
			generator,
			clock,
			jwks_fetcher,
			publisher,
			config,
		}
	}

	pub async fn handle(
		&self,
		command: UpdateClientConfigurationCommand<'_>,
	) -> Result<ClientInformation, DomainError> {
		let token = bearer_hash(self.hasher.as_ref(), command.bearer_token)?;

		// 1. Pre-comprobación de lectura (la transacción se suelta sin confirmar).
		let current = {
			let mut tx = self.uow.begin().await?;
			authorize_client(&mut *tx, command.client_id, &token).await?
		};

		// 2. Cuerpo, identidad y metadatos.
		let request = RegistrationRequest::parse(command.body)?;
		if request
			.client_id()
			.is_some_and(|claimed| claimed != current.id().as_str())
		{
			return Err(DomainError::invalid_client_metadata(
				"FR-059: una actualización no puede cambiar el client_id",
			));
		}
		let claimed_secret = request
			.client_secret()
			.map(|secret| self.hasher.hash_client_secret(secret.expose()))
			.transpose()?;
		ensure_secret_claim(&current, claimed_secret.as_ref())?;
		let draft = request.into_draft();
		let metadata = self.validate(draft.clone(), &current)?;

		// 3. `jwks_uri`, solo tras autorizar.
		verify_jwks_uri(self.jwks_fetcher.as_ref(), &metadata).await?;

		// 4. Transacción final autoritativa.
		self.apply(command.client_id, &token, draft, claimed_secret.as_ref())
			.await
	}

	/// Valida contra el origen y el nivel de confianza vigentes del cliente.
	fn validate(
		&self,
		draft: ClientMetadataDraft,
		client: &Client,
	) -> Result<ClientMetadata, DomainError> {
		let context = ValidationContext {
			origin: client.origin(),
			scope_catalog: &self.config.scope_catalog,
			trust_level: client.trust_level(),
			algorithm_policy: &self.config.algorithm_policy,
		};
		ClientMetadata::validate(draft, &context)
	}

	async fn apply(
		&self,
		raw_client_id: &str,
		token: &crate::client_registry::domain::TokenHash,
		draft: ClientMetadataDraft,
		claimed_secret: Option<&ClientSecretHash>,
	) -> Result<ClientInformation, DomainError> {
		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		let mut client = authorize_client(&mut *tx, raw_client_id, token).await?;
		// El cliente pudo cambiar desde la pre-comprobación (otro nivel de
		// confianza, otro secreto): se vuelve a comprobar y a validar.
		ensure_secret_claim(&client, claimed_secret)?;
		let metadata = self.validate(draft, &client)?;

		// FR-062: secreto nuevo solo al pasar de un método sin secreto a uno con secreto.
		let needs_new_secret = !client.metadata().token_endpoint_auth_method().uses_secret()
			&& metadata.token_endpoint_auth_method().uses_secret();
		let new_secret = needs_new_secret
			.then(|| self.generator.client_secret())
			.transpose()?;
		let new_secret_hash = new_secret
			.as_ref()
			.map(|secret| self.hasher.hash_client_secret(secret.expose()))
			.transpose()?;
		// FR-061: el token rota siempre.
		let new_token = self.generator.registration_access_token()?;
		let new_token_hash = self.hasher.hash_token(new_token.expose())?;

		let actor = Actor::Client(client.id().clone());
		client.replace_metadata(metadata, new_token_hash, new_secret_hash, now, actor)?;
		let events: Vec<DomainEvent> = client
			.pull_events()
			.into_iter()
			.map(DomainEvent::from)
			.collect();
		tx.clients().save(&client).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(ClientInformation::new(
			&client,
			self.config.registration_client_uri(client.id()),
			Some(new_token),
			new_secret,
		))
	}
}

/// FR-060: un `client_secret` enviado debe coincidir con el vigente. Un
/// cliente sin secreto no coincide con ninguno.
fn ensure_secret_claim(
	client: &Client,
	claimed: Option<&ClientSecretHash>,
) -> Result<(), DomainError> {
	match claimed {
		Some(hash) if !client.secret_matches(hash) => Err(DomainError::invalid_client_metadata(
			"FR-060: el client_secret enviado no coincide con el vigente",
		)),
		_ => Ok(()),
	}
}
