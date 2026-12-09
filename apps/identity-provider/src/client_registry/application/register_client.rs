//! Caso de uso: registrar un cliente (RFC 7591), abierto o con initial
//! access token.

use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;

use super::config::RegistryConfig;
use super::dto::{ClientInformation, RegistrationRequest};
use super::ports::{
	Clock, DomainEvent, EventPublisher, JwksFetcher, SecretGenerator, SecretHasher, Transaction,
	UnitOfWork,
};
use super::support::{
	Redacted, check_rate_limit, invalid_token, publish_after_commit, record_audit, verify_jwks_uri,
};
use crate::client_registry::domain::{
	Client, ClientMetadata, ClientSecretHash, RegistrationData, RegistrationOrigin, TokenHash,
	TrustLevel, ValidationContext,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Intentos de generar un `client_id` que no choque con uno existente
/// (BR-010). Con 32 caracteres aleatorios un choque es casi imposible; el
/// reintento protege de un generador defectuoso sin entrar en un bucle.
const CLIENT_ID_ATTEMPTS: usize = 3;

/// Solicitud de registro. El adaptador del borde extrae el token Bearer de
/// la cabecera `Authorization` y la IP del socket (D-21).
#[derive(Clone, Copy)]
pub struct RegisterClientCommand<'a> {
	/// Cuerpo JSON sin interpretar (FR-012).
	pub body: &'a [u8],
	/// Initial access token presentado, si lo hay (FR-007, FR-008).
	pub bearer_token: Option<&'a str>,
	pub client_ip: IpAddr,
}

/// El token Bearer y el cuerpo (que puede llevar un `client_secret`) no se
/// imprimen (NFR-003).
impl fmt::Debug for RegisterClientCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("RegisterClientCommand")
			.field("body_len", &self.body.len())
			.field("bearer_token", &self.bearer_token.map(|_| Redacted))
			.field("client_ip", &self.client_ip)
			.finish()
	}
}

/// Registra un cliente (FR-001…FR-014, FR-053, FR-054, FR-092).
///
/// Orden de las comprobaciones (D-15, D-37):
/// 1. Límite por IP (429), antes de mirar el token.
/// 2. Initial access token, si viene (401), sin efectos.
/// 3. Interpretar y validar los metadatos y, solo entonces, consultar el
///    `jwks_uri`. Si falla y había token válido, el token se consume en una
///    transacción aparte (FR-011).
/// 4. Transacción final **autoritativa**: vuelve a comprobar el límite y el
///    token, crea el cliente, consume el token, anota el intento y la
///    auditoría. Los eventos se publican después de confirmarla.
pub struct RegisterClient {
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
	generator: Arc<dyn SecretGenerator>,
	clock: Arc<dyn Clock>,
	jwks_fetcher: Arc<dyn JwksFetcher>,
	publisher: Arc<dyn EventPublisher>,
	config: Arc<RegistryConfig>,
}

impl RegisterClient {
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
		command: RegisterClientCommand<'_>,
	) -> Result<ClientInformation, DomainError> {
		let token_hash = self.authenticate(&command).await?;
		let origin = if token_hash.is_some() {
			RegistrationOrigin::Token
		} else {
			RegistrationOrigin::Open
		};
		let metadata = match self.validate(command.body, origin).await {
			Ok(metadata) => metadata,
			Err(error) => {
				return Err(self
					.fail_validation(error, token_hash.as_ref(), command.client_ip)
					.await);
			}
		};
		self.create(metadata, origin, token_hash, command.client_ip)
			.await
	}

	/// Pasos 1 y 2: límite por IP y, si hay Bearer, que el token sea válido.
	/// Es una lectura: no deja efectos.
	async fn authenticate(
		&self,
		command: &RegisterClientCommand<'_>,
	) -> Result<Option<TokenHash>, DomainError> {
		let now = self.clock.now();
		let token_hash = command
			.bearer_token
			.map(|token| self.hasher.hash_token(token))
			.transpose()?;
		let mut tx = self.uow.begin().await?;
		check_rate_limit(&mut *tx, &self.config.rate_limit, command.client_ip, now).await?;
		if let Some(hash) = &token_hash {
			// Se consume una copia que no se guarda: solo sirve para decidir
			// si el token vale ahora (existe, vigente, sin usar, sin revocar).
			let mut token = tx
				.initial_access_tokens()
				.find_by_hash(hash)
				.await?
				.ok_or_else(invalid_token)?;
			token.consume(now)?;
		}
		Ok(token_hash)
	}

	/// Paso 3: interpretar, validar y comprobar el `jwks_uri` (FR-092), que
	/// solo se consulta tras autenticar el token y comprobar el límite.
	async fn validate(
		&self,
		body: &[u8],
		origin: RegistrationOrigin,
	) -> Result<ClientMetadata, DomainError> {
		let request = RegistrationRequest::parse(body)?;
		let context = ValidationContext {
			origin,
			scope_catalog: &self.config.scope_catalog,
			trust_level: TrustLevel::ThirdParty,
			algorithm_policy: &self.config.algorithm_policy,
		};
		let metadata = ClientMetadata::validate(request.into_draft(), &context)?;
		verify_jwks_uri(self.jwks_fetcher.as_ref(), &metadata).await?;
		Ok(metadata)
	}

	/// Una validación fallida con token válido lo consume (FR-011, D-13) y
	/// devuelve el error original. Si el token ya no vale, o falla el
	/// almacenamiento, devuelve ese error en su lugar.
	async fn fail_validation(
		&self,
		error: DomainError,
		token_hash: Option<&TokenHash>,
		ip: IpAddr,
	) -> DomainError {
		let Some(hash) = token_hash else {
			return error;
		};
		match self.burn_token(hash, ip).await {
			Ok(()) => error,
			Err(burn_error) => burn_error,
		}
	}

	/// Transacción aparte que consume el token de un intento fallido y
	/// audita su uso. Vuelve a comprobar el límite (D-15: un 429 no consume).
	async fn burn_token(&self, hash: &TokenHash, ip: IpAddr) -> Result<(), DomainError> {
		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		check_rate_limit(&mut *tx, &self.config.rate_limit, ip, now).await?;
		let events = consume_token(&mut *tx, hash, now).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(())
	}

	/// Paso 4: transacción final autoritativa (D-37).
	async fn create(
		&self,
		metadata: ClientMetadata,
		origin: RegistrationOrigin,
		token_hash: Option<TokenHash>,
		ip: IpAddr,
	) -> Result<ClientInformation, DomainError> {
		// FR-003 / FR-004: solo hay secreto si el método lo usa.
		let client_secret = metadata
			.token_endpoint_auth_method()
			.uses_secret()
			.then(|| self.generator.client_secret())
			.transpose()?;
		let secret_hash = client_secret
			.as_ref()
			.map(|secret| self.hasher.hash_client_secret(secret.expose()))
			.transpose()?;
		let registration_token = self.generator.registration_access_token()?;
		let registration_token_hash = self.hasher.hash_token(registration_token.expose())?;

		let mut tx = self.uow.begin().await?;
		let now = self.clock.now();
		check_rate_limit(&mut *tx, &self.config.rate_limit, ip, now).await?;
		let mut events: Vec<DomainEvent> = Vec::new();
		let client = self
			.insert_client(
				&mut *tx,
				NewClient {
					metadata: &metadata,
					origin,
					secret_hash,
					registration_token_hash,
					issued_at: now,
				},
				&mut events,
			)
			.await?;
		if let Some(hash) = &token_hash {
			events.extend(consume_token(&mut *tx, hash, now).await?);
		}
		// FR-054: todo registro completado cuenta para el límite.
		tx.registration_attempts().record_completed(ip, now).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(ClientInformation::new(
			&client,
			self.config.registration_client_uri(client.id()),
			Some(registration_token),
			client_secret,
		))
	}

	/// Crea y guarda el cliente con un `client_id` nuevo; si choca con uno
	/// existente (también revocado, BR-010) genera otro.
	async fn insert_client(
		&self,
		tx: &mut dyn Transaction,
		new: NewClient<'_>,
		events: &mut Vec<DomainEvent>,
	) -> Result<Client, DomainError> {
		for _ in 0..CLIENT_ID_ATTEMPTS {
			let mut client = Client::register(RegistrationData {
				client_id: self.generator.client_id()?,
				metadata: new.metadata.clone(),
				origin: new.origin,
				secret_hash: new.secret_hash.clone(),
				registration_token_hash: new.registration_token_hash.clone(),
				issued_at: new.issued_at,
			})?;
			let client_events = client.pull_events();
			match tx.clients().insert(&client).await {
				Ok(()) => {
					events.extend(client_events.into_iter().map(DomainEvent::from));
					return Ok(client);
				}
				Err(DomainError::Conflict { .. }) => {}
				Err(error) => return Err(error),
			}
		}
		Err(DomainError::unavailable(
			"BR-010: no se pudo generar un client_id único",
		))
	}
}

/// Datos con los que `insert_client` construye cada intento.
struct NewClient<'a> {
	metadata: &'a ClientMetadata,
	origin: RegistrationOrigin,
	secret_hash: Option<ClientSecretHash>,
	registration_token_hash: TokenHash,
	issued_at: Timestamp,
}

/// Consume el initial access token dentro de la transacción y devuelve sus
/// eventos. Inexistente, expirado, usado o revocado es `Unauthenticated`
/// (FR-010).
async fn consume_token(
	tx: &mut dyn Transaction,
	hash: &TokenHash,
	now: Timestamp,
) -> Result<Vec<DomainEvent>, DomainError> {
	let mut token = tx
		.initial_access_tokens()
		.find_by_hash(hash)
		.await?
		.ok_or_else(invalid_token)?;
	token.consume(now)?;
	let events = token.pull_events();
	tx.initial_access_tokens().save(&token).await?;
	Ok(events.into_iter().map(DomainEvent::from).collect())
}
