//! Casos de uso de administración que cambian un cliente: estado (US-017),
//! nivel de confianza (US-018) y rotación del secreto (US-019).
//!
//! Todos siguen el mismo orden: autenticar al administrador (FR-070) antes de
//! cualquier efecto → cargar → mutar (la regla la protege el agregado) →
//! guardar → auditar, todo en una transacción → confirmar → publicar los
//! eventos. El administrador no puede modificar los metadatos de un cliente
//! (BR-018): por eso no hay un caso de uso para ello.

use std::sync::Arc;

use super::admin_command::AdminClientCommand;
use super::admin_error::AdminError;
use super::config::RegistryConfig;
use super::ports::{
	AdminAuthenticator, ClientSecret, Clock, DomainEvent, EventPublisher, SecretGenerator,
	SecretHasher, UnitOfWork,
};
use super::queries::ClientSummary;
use super::support::{load_client, publish_after_commit, record_audit};
use crate::client_registry::domain::{Actor, Client, ClientId};
use crate::shared_kernel::Timestamp;

/// Piezas comunes de los casos de uso de administración sobre un cliente.
struct AdminClientMutation {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	publisher: Arc<dyn EventPublisher>,
}

impl AdminClientMutation {
	fn new(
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

	/// FR-070: sin administrador autenticado no se ejecuta nada.
	async fn authenticate(&self, authorization_header: Option<&str>) -> Result<(), AdminError> {
		self.authenticator
			.authenticate(authorization_header)
			.await?;
		Ok(())
	}

	/// Carga el cliente, aplica `mutate` (que llama al método del agregado),
	/// lo guarda y audita en la misma transacción, la confirma y publica los
	/// eventos. Devuelve el cliente ya confirmado.
	async fn apply(
		&self,
		raw_client_id: &str,
		mutate: impl FnOnce(&mut Client, Timestamp) -> Result<(), AdminError>,
	) -> Result<Client, AdminError> {
		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		let mut client = load_client(&mut *tx, raw_client_id).await?;
		mutate(&mut client, now)?;
		let events: Vec<DomainEvent> = client
			.pull_events()
			.into_iter()
			.map(DomainEvent::from)
			.collect();
		tx.clients().save(&client).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(client)
	}
}

// ---- Estado (US-017) -------------------------------------------------------

/// Suspende un cliente activo (FR-075, BR-009). Una transición que no existe
/// → `InvalidStateTransition` (FR-079, FR-078).
pub struct SuspendClient {
	mutation: AdminClientMutation,
}

impl SuspendClient {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientSummary, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				client.suspend(now, Actor::Administrator)?;
				Ok(())
			})
			.await?;
		Ok(ClientSummary::from_client(&client))
	}
}

/// Reactiva un cliente suspendido (FR-076, BR-009).
pub struct ReactivateClient {
	mutation: AdminClientMutation,
}

impl ReactivateClient {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientSummary, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				client.reactivate(now, Actor::Administrator)?;
				Ok(())
			})
			.await?;
		Ok(ClientSummary::from_client(&client))
	}
}

/// Revoca un cliente activo o suspendido, de forma definitiva (FR-077,
/// BR-009). Invalida su registration access token (FR-066).
pub struct RevokeClient {
	mutation: AdminClientMutation,
}

impl RevokeClient {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientSummary, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				client.revoke(now, Actor::Administrator)?;
				Ok(())
			})
			.await?;
		Ok(ClientSummary::from_client(&client))
	}
}

// ---- Nivel de confianza (US-018) -------------------------------------------

/// Promueve un cliente tercero a propio y recorta sus scopes al nuevo nivel
/// (FR-080, FR-082, BR-001). Ya propio o revocado →
/// `InvalidStateTransition` (D-12, FR-078).
pub struct PromoteClient {
	mutation: AdminClientMutation,
	config: Arc<RegistryConfig>,
}

impl PromoteClient {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
		config: Arc<RegistryConfig>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
			config,
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientSummary, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let catalog = &self.config.scope_catalog;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				client.promote(catalog, now, Actor::Administrator)?;
				Ok(())
			})
			.await?;
		Ok(ClientSummary::from_client(&client))
	}
}

/// Degrada un cliente propio a tercero y recorta sus scopes a los base
/// (FR-081, FR-082, BR-021). Ya tercero o revocado →
/// `InvalidStateTransition` (D-12, FR-078).
pub struct DemoteClient {
	mutation: AdminClientMutation,
	config: Arc<RegistryConfig>,
}

impl DemoteClient {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
		config: Arc<RegistryConfig>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
			config,
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<ClientSummary, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let catalog = &self.config.scope_catalog;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				client.demote(catalog, now, Actor::Administrator)?;
				Ok(())
			})
			.await?;
		Ok(ClientSummary::from_client(&client))
	}
}

// ---- Rotación del secreto (US-019) -----------------------------------------

/// Secreto rotado: el valor en claro se entrega una sola vez (FR-083,
/// NFR-002). `Debug` no lo imprime.
#[derive(Debug)]
pub struct RotatedClientSecret {
	client_id: ClientId,
	client_secret: ClientSecret,
}

impl RotatedClientSecret {
	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}

	/// El secreto nuevo en claro; solo se entrega ahora.
	pub fn client_secret(&self) -> &ClientSecret {
		&self.client_secret
	}
}

/// Rota el `client_secret` de un cliente con `client_secret_basic` o
/// `client_secret_post`: genera uno nuevo, lo devuelve una sola vez e invalida
/// el anterior de inmediato (FR-083, BR-007). Un cliente sin secreto →
/// `ClientHasNoSecret` (FR-084); suspendido o revocado →
/// `InvalidStateTransition` (D-12).
pub struct RotateClientSecretByAdmin {
	mutation: AdminClientMutation,
	hasher: Arc<dyn SecretHasher>,
	generator: Arc<dyn SecretGenerator>,
}

impl RotateClientSecretByAdmin {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		hasher: Arc<dyn SecretHasher>,
		generator: Arc<dyn SecretGenerator>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			mutation: AdminClientMutation::new(authenticator, uow, clock, publisher),
			hasher,
			generator,
		}
	}

	pub async fn handle(
		&self,
		command: AdminClientCommand<'_>,
	) -> Result<RotatedClientSecret, AdminError> {
		self.mutation
			.authenticate(command.authorization_header)
			.await?;
		let mut issued = None;
		let client = self
			.mutation
			.apply(command.client_id, |client, now| {
				// FR-084: no lo condiciona al estado y no se genera ningún
				// secreto.
				if !client.metadata().token_endpoint_auth_method().uses_secret() {
					return Err(AdminError::ClientHasNoSecret);
				}
				let client_secret = self.generator.client_secret()?;
				let new_hash = self.hasher.hash_client_secret(client_secret.expose())?;
				client.rotate_secret(new_hash, now, Actor::Administrator)?;
				issued = Some(client_secret);
				Ok(())
			})
			.await?;
		let client_secret = issued
			.ok_or_else(|| AdminError::Unavailable("la rotación no generó secreto".to_owned()))?;
		Ok(RotatedClientSecret {
			client_id: client.id().clone(),
			client_secret,
		})
	}
}
