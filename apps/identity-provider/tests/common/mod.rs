//! Fixture compartida de las pruebas de aceptación de `client-registry`.
//!
//! Arma los casos de uso con adaptadores en memoria, un reloj manual, un
//! generador de secretos determinista (o el real) y un `JwksFetcher` falso
//! configurable. Solo usa la API pública del crate.

#![allow(dead_code)]

pub mod http;

use std::collections::{HashMap, VecDeque};
use std::fmt::Debug;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use identity_provider::client_registry::application::ports::{
	AdminAuthError, AdminAuthenticator, ClientSecret, Clock, EventPublisher,
	InitialAccessTokenValue, JwksFetcher, RegistrationAccessToken, SecretGenerator, SecretHasher,
	Transaction, UnitOfWork,
};
use identity_provider::client_registry::application::queries::{
	AuditEventView, ClientDetail, ClientQueries, ClientSummary,
};
use identity_provider::client_registry::application::{
	AdminClientCommand, AdminError, ClientInformation, DeleteClientRegistration,
	DeleteClientRegistrationCommand, DemoteClient, GetClientConfiguration,
	GetClientConfigurationQuery, GetClientDetail, IssueInitialAccessToken, ListAuditEvents,
	ListClients, LookupClient, PromoteClient, ReactivateClient, RegisterClient,
	RegisterClientCommand, RegistryConfig, RevokeClient, RevokeInitialAccessToken,
	RevokeInitialAccessTokenCommand, RotateClientSecretByAdmin, SecretVerification, SuspendClient,
	UpdateClientConfiguration, UpdateClientConfigurationCommand, VerifyClientSecret,
	VerifyClientSecretCommand,
};
use identity_provider::client_registry::domain::{
	AbsoluteUrl, Client, ClientId, InitialAccessToken, InitialAccessTokenId, Jwks,
};
use identity_provider::client_registry::infrastructure::crypto::{
	OsSecretGenerator, Sha256SecretHasher,
};
use identity_provider::client_registry::infrastructure::memory::{
	InMemoryEventPublisher, InMemoryStore, ManualClock,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};

/// 2026-11-23 10:00:00 UTC, el instante de los escenarios Gherkin.
pub const T0: i64 = 1_795_428_000;
pub const REGISTRATION_ENDPOINT: &str = "https://idp.yimall.co/register";
pub const IP_A: &str = "203.0.113.10";
pub const IP_B: &str = "198.51.100.7";
pub const FIXED_CLIENT_ID: &str = "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d";
pub const OTHER_CLIENT_ID: &str = "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1";

pub fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

pub fn ip(raw: &str) -> IpAddr {
	raw.parse().expect("IP de prueba válida")
}

// ---- Generador determinista --------------------------------------------

/// Genera valores predecibles (`test-client-secret-N`...) para poder buscar
/// los valores en claro en el almacenamiento, la auditoría y los `Debug`.
/// Permite forzar los próximos `client_id`.
#[derive(Default)]
pub struct TestGenerator {
	counter: AtomicU64,
	forced_client_ids: Mutex<VecDeque<String>>,
	forced_initial_tokens: Mutex<VecDeque<String>>,
}

impl TestGenerator {
	fn next(&self) -> u64 {
		self.counter.fetch_add(1, Ordering::SeqCst)
	}

	/// Los próximos `client_id` generados, en orden.
	pub fn force_client_ids(&self, ids: &[&str]) {
		let mut queue = self
			.forced_client_ids
			.lock()
			.unwrap_or_else(PoisonError::into_inner);
		queue.extend(ids.iter().map(|id| (*id).to_owned()));
	}

	/// Los próximos valores en claro de initial access token, en orden: así
	/// una prueba conoce el valor que emitirá `IssueInitialAccessToken`.
	pub fn force_initial_token_values(&self, values: &[&str]) {
		let mut queue = self
			.forced_initial_tokens
			.lock()
			.unwrap_or_else(PoisonError::into_inner);
		queue.extend(values.iter().map(|value| (*value).to_owned()));
	}
}

impl SecretGenerator for TestGenerator {
	fn client_id(&self) -> Result<ClientId, DomainError> {
		let forced = self
			.forced_client_ids
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.pop_front();
		match forced {
			Some(id) => ClientId::parse(&id),
			None => ClientId::parse(&format!("cid{:029}", self.next())),
		}
	}

	fn client_secret(&self) -> Result<ClientSecret, DomainError> {
		Ok(ClientSecret::new(format!(
			"test-client-secret-{}",
			self.next()
		)))
	}

	fn registration_access_token(&self) -> Result<RegistrationAccessToken, DomainError> {
		Ok(RegistrationAccessToken::new(format!(
			"test-registration-token-{}",
			self.next()
		)))
	}

	fn initial_access_token(&self) -> Result<InitialAccessTokenValue, DomainError> {
		let forced = self
			.forced_initial_tokens
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.pop_front();
		Ok(InitialAccessTokenValue::new(forced.unwrap_or_else(|| {
			format!("test-initial-token-{}", self.next())
		})))
	}

	fn initial_access_token_id(&self) -> Result<InitialAccessTokenId, DomainError> {
		InitialAccessTokenId::parse(&format!("iat-test-{}", self.next()))
	}
}

// ---- JwksFetcher falso -------------------------------------------------

pub fn rsa_jwks() -> Jwks {
	Jwks::parse(r#"{"keys":[{"kty":"RSA","n":"sXchDaQebHnPiGvyDOAT4saGEUetSyo9","e":"AQAB"}]}"#)
		.expect("JWKS de prueba válido")
}

/// Por defecto toda URL es accesible y publica un JWK Set válido; cada URL
/// puede configurarse para fallar. Registra las URLs consultadas.
/// Gancho asíncrono que se ejecuta durante cada consulta.
type FetchHook = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

#[derive(Default)]
pub struct FakeJwksFetcher {
	overrides: Mutex<HashMap<String, Result<Jwks, DomainError>>>,
	calls: Mutex<Vec<String>>,
	on_fetch: Mutex<Option<FetchHook>>,
}

impl FakeJwksFetcher {
	fn key(uri: &str) -> String {
		AbsoluteUrl::parse(uri)
			.expect("URL de prueba válida")
			.as_str()
			.to_owned()
	}

	fn set(&self, uri: &str, outcome: Result<Jwks, DomainError>) {
		self.overrides
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.insert(Self::key(uri), outcome);
	}

	/// La URL no es accesible (FR-092).
	pub fn set_unreachable(&self, uri: &str) {
		self.set(
			uri,
			Err(DomainError::invalid_client_metadata("inaccesible")),
		);
	}

	/// La URL devuelve algo que no es un JWK Set válido (FR-092).
	pub fn set_invalid_document(&self, uri: &str) {
		self.set(
			uri,
			Err(DomainError::invalid_client_metadata("no es un JWK Set")),
		);
	}

	/// URLs consultadas hasta ahora, en orden.
	pub fn calls(&self) -> Vec<String> {
		self.calls
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}

	pub fn fetch_count(&self) -> usize {
		self.calls().len()
	}

	/// Código que se ejecuta durante cada consulta, sin ningún cerrojo
	/// tomado: simula lo que ocurre en el almacén mientras el registro espera
	/// la red (D-37).
	pub fn set_on_fetch<Fut>(&self, hook: impl Fn() -> Fut + Send + Sync + 'static)
	where
		Fut: Future<Output = ()> + Send + 'static,
	{
		let hook: FetchHook = Arc::new(move || Box::pin(hook()));
		*self.on_fetch.lock().unwrap_or_else(PoisonError::into_inner) = Some(hook);
	}
}

#[async_trait]
impl JwksFetcher for FakeJwksFetcher {
	async fn fetch(&self, uri: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		self.calls
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(uri.as_str().to_owned());
		let hook = self
			.on_fetch
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone();
		if let Some(hook) = hook {
			hook().await;
		}
		self.overrides
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.get(uri.as_str())
			.cloned()
			.unwrap_or_else(|| Ok(rsa_jwks()))
	}
}

// ---- Administrador y dobles con contadores ------------------------------

/// Credencial del administrador autenticado por `identity-and-accounts`.
pub const ADMIN_AUTH: &str = "Bearer admin-test-token";
/// Credencial de un usuario autenticado que NO es administrador.
pub const USER_AUTH: &str = "Bearer user-test-token";
/// Credencial de un administrador que se autenticó sin `mfa` (FR-096).
pub const ADMIN_WITHOUT_MFA_AUTH: &str = "Bearer admin-sin-mfa-test-token";

/// ACL falsa hacia `identity-and-accounts` (FR-070): sin credencial →
/// `Unauthenticated`; un usuario que no es administrador → `Forbidden`.
/// Cuenta las consultas recibidas.
#[derive(Default)]
pub struct TestAdminAuthenticator {
	calls: AtomicUsize,
}

impl TestAdminAuthenticator {
	pub fn calls(&self) -> usize {
		self.calls.load(Ordering::SeqCst)
	}
}

#[async_trait]
impl AdminAuthenticator for TestAdminAuthenticator {
	async fn authenticate(&self, authorization: Option<&str>) -> Result<(), AdminAuthError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		match authorization {
			Some(ADMIN_AUTH) => Ok(()),
			Some(USER_AUTH) => Err(AdminAuthError::Forbidden),
			Some(ADMIN_WITHOUT_MFA_AUTH) => Err(AdminAuthError::InsufficientUserAuthentication),
			_ => Err(AdminAuthError::Unauthenticated),
		}
	}
}

/// `UnitOfWork` que cuenta las transacciones abiertas: permite comprobar que
/// un rechazo de autenticación no toca el almacén (FR-070).
pub struct CountingUnitOfWork {
	inner: InMemoryStore,
	begins: AtomicUsize,
}

impl CountingUnitOfWork {
	pub fn new(inner: InMemoryStore) -> Self {
		Self {
			inner,
			begins: AtomicUsize::new(0),
		}
	}

	pub fn begins(&self) -> usize {
		self.begins.load(Ordering::SeqCst)
	}
}

#[async_trait]
impl UnitOfWork for CountingUnitOfWork {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		self.begins.fetch_add(1, Ordering::SeqCst);
		self.inner.begin().await
	}
}

/// `ClientQueries` que cuenta las lecturas.
pub struct CountingQueries {
	inner: InMemoryStore,
	calls: AtomicUsize,
}

impl CountingQueries {
	pub fn new(inner: InMemoryStore) -> Self {
		Self {
			inner,
			calls: AtomicUsize::new(0),
		}
	}

	pub fn calls(&self) -> usize {
		self.calls.load(Ordering::SeqCst)
	}
}

#[async_trait]
impl ClientQueries for CountingQueries {
	async fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		self.inner.list_clients().await
	}

	async fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		self.inner.get_client(id).await
	}

	async fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		self.inner.list_audit_events().await
	}
}

/// Todos los casos de uso de administración y de consulta interna, listos
/// para usarse desde ganchos `'static` (se comparte con `Arc`).
///
/// Los campos son los handlers reales; los métodos de conveniencia los
/// invocan como el administrador autenticado y esperan éxito (sustituyen
/// los atajos que manipulaban el almacén directamente).
pub struct AdminUseCases {
	pub issue_initial_token: IssueInitialAccessToken,
	pub revoke_initial_token: RevokeInitialAccessToken,
	pub suspend_client: SuspendClient,
	pub reactivate_client: ReactivateClient,
	pub revoke_client: RevokeClient,
	pub promote_client: PromoteClient,
	pub demote_client: DemoteClient,
	pub rotate_secret: RotateClientSecretByAdmin,
	pub list_clients: ListClients,
	pub get_client_detail: GetClientDetail,
	pub list_audit_events: ListAuditEvents,
	pub lookup_client: LookupClient,
	pub verify_secret: VerifyClientSecret,
	store: InMemoryStore,
	hasher: Sha256SecretHasher,
	generator: Arc<TestGenerator>,
}

impl AdminUseCases {
	pub fn command<'a>(
		authorization_header: Option<&'a str>,
		client_id: &'a str,
	) -> AdminClientCommand<'a> {
		AdminClientCommand {
			authorization_header,
			client_id,
		}
	}

	fn as_admin(client_id: &str) -> AdminClientCommand<'_> {
		Self::command(Some(ADMIN_AUTH), client_id)
	}

	/// Emite un initial access token cuyo valor en claro es `value`.
	pub async fn issue_token(&self, value: &str) -> InitialAccessTokenId {
		self.generator.force_initial_token_values(&[value]);
		let issued = self
			.issue_initial_token
			.handle(Some(ADMIN_AUTH))
			.await
			.expect("el administrador emite el token");
		issued.id().clone()
	}

	/// Revoca el token cuyo valor en claro es `value`.
	pub async fn revoke_token(&self, value: &str) {
		let hash = self.hasher.hash_token(value).expect("hash válido");
		let id = {
			let mut tx = self.store.begin().await.expect("transacción");
			tx.initial_access_tokens()
				.find_by_hash(&hash)
				.await
				.expect("consulta")
				.expect("el token existe")
				.id()
				.clone()
		};
		self.revoke_initial_token
			.handle(RevokeInitialAccessTokenCommand {
				authorization_header: Some(ADMIN_AUTH),
				token_id: id.as_str(),
			})
			.await
			.expect("el administrador revoca el token");
	}

	pub async fn suspend(&self, client_id: &str) {
		self.suspend_client
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador suspende");
	}

	pub async fn reactivate(&self, client_id: &str) {
		self.reactivate_client
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador reactiva");
	}

	pub async fn revoke(&self, client_id: &str) {
		self.revoke_client
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador revoca");
	}

	pub async fn promote(&self, client_id: &str) {
		self.promote_client
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador promueve");
	}

	pub async fn demote(&self, client_id: &str) {
		self.demote_client
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador degrada");
	}

	/// Rota el secreto y devuelve el nuevo valor en claro.
	pub async fn rotate(&self, client_id: &str) -> String {
		self.rotate_secret
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador rota el secreto")
			.client_secret()
			.expose()
			.to_owned()
	}

	/// Detalle del cliente consultado como administrador.
	pub async fn detail(&self, client_id: &str) -> ClientDetail {
		self.get_client_detail
			.handle(Self::as_admin(client_id))
			.await
			.expect("el administrador consulta el cliente")
	}

	pub async fn verify(
		&self,
		client_id: &str,
		secret: &str,
	) -> Result<SecretVerification, DomainError> {
		self.verify_secret
			.handle(VerifyClientSecretCommand { client_id, secret })
			.await
	}
}

// ---- Fixture ------------------------------------------------------------

pub struct Fixture {
	pub store: InMemoryStore,
	pub clock: ManualClock,
	pub publisher: InMemoryEventPublisher,
	pub jwks: Arc<FakeJwksFetcher>,
	pub generator: Arc<TestGenerator>,
	pub hasher: Sha256SecretHasher,
	pub auth: Arc<TestAdminAuthenticator>,
	pub uow: Arc<CountingUnitOfWork>,
	pub queries: Arc<CountingQueries>,
	pub register: RegisterClient,
	pub get: GetClientConfiguration,
	pub update: UpdateClientConfiguration,
	pub delete: DeleteClientRegistration,
	pub admin: Arc<AdminUseCases>,
}

impl Fixture {
	/// Configuración del MVP y generador determinista.
	pub fn new() -> Self {
		Self::build(RegistryConfig::new(REGISTRATION_ENDPOINT), false)
	}

	/// Con una configuración propia (catálogo, política o límite).
	pub fn with_config(config: RegistryConfig) -> Self {
		Self::build(config, false)
	}

	/// Con el generador criptográfico real (`OsSecretGenerator`).
	pub fn with_real_generator() -> Self {
		Self::build(RegistryConfig::new(REGISTRATION_ENDPOINT), true)
	}

	fn build(config: RegistryConfig, real_generator: bool) -> Self {
		let store = InMemoryStore::new();
		let clock = ManualClock::new(ts(T0));
		let publisher = InMemoryEventPublisher::new();
		let jwks = Arc::new(FakeJwksFetcher::default());
		let generator = Arc::new(TestGenerator::default());
		let hasher = Sha256SecretHasher;
		let config = Arc::new(config);
		let auth = Arc::new(TestAdminAuthenticator::default());
		let counting_uow = Arc::new(CountingUnitOfWork::new(store.clone()));
		let counting_queries = Arc::new(CountingQueries::new(store.clone()));

		let uow: Arc<dyn UnitOfWork> = counting_uow.clone();
		let queries: Arc<dyn ClientQueries> = counting_queries.clone();
		let authenticator: Arc<dyn AdminAuthenticator> = auth.clone();
		let hasher_port: Arc<dyn SecretHasher> = Arc::new(hasher);
		let generator_port: Arc<dyn SecretGenerator> = if real_generator {
			Arc::new(OsSecretGenerator)
		} else {
			generator.clone()
		};
		let clock_port: Arc<dyn Clock> = Arc::new(clock.clone());
		let fetcher_port: Arc<dyn JwksFetcher> = jwks.clone();
		let publisher_port: Arc<dyn EventPublisher> = Arc::new(publisher.clone());

		let register = RegisterClient::new(
			uow.clone(),
			hasher_port.clone(),
			generator_port.clone(),
			clock_port.clone(),
			fetcher_port.clone(),
			publisher_port.clone(),
			config.clone(),
		);
		let get = GetClientConfiguration::new(uow.clone(), hasher_port.clone(), config.clone());
		let update = UpdateClientConfiguration::new(
			uow.clone(),
			hasher_port.clone(),
			generator_port.clone(),
			clock_port.clone(),
			fetcher_port,
			publisher_port.clone(),
			config.clone(),
		);
		let delete = DeleteClientRegistration::new(
			uow.clone(),
			hasher_port.clone(),
			clock_port.clone(),
			publisher_port.clone(),
		);
		let admin = Arc::new(AdminUseCases {
			issue_initial_token: IssueInitialAccessToken::new(
				authenticator.clone(),
				uow.clone(),
				hasher_port.clone(),
				generator_port.clone(),
				clock_port.clone(),
				publisher_port.clone(),
			),
			revoke_initial_token: RevokeInitialAccessToken::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
			),
			suspend_client: SuspendClient::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
			),
			reactivate_client: ReactivateClient::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
			),
			revoke_client: RevokeClient::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
			),
			promote_client: PromoteClient::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
				config.clone(),
			),
			demote_client: DemoteClient::new(
				authenticator.clone(),
				uow.clone(),
				clock_port.clone(),
				publisher_port.clone(),
				config,
			),
			rotate_secret: RotateClientSecretByAdmin::new(
				authenticator.clone(),
				uow.clone(),
				hasher_port.clone(),
				generator_port,
				clock_port,
				publisher_port,
			),
			list_clients: ListClients::new(authenticator.clone(), queries.clone()),
			get_client_detail: GetClientDetail::new(authenticator.clone(), queries.clone()),
			list_audit_events: ListAuditEvents::new(authenticator, queries.clone()),
			lookup_client: LookupClient::new(queries),
			verify_secret: VerifyClientSecret::new(uow, hasher_port),
			store: store.clone(),
			hasher,
			generator: generator.clone(),
		});
		Self {
			store,
			clock,
			publisher,
			jwks,
			generator,
			hasher,
			auth,
			uow: counting_uow,
			queries: counting_queries,
			register,
			get,
			update,
			delete,
			admin,
		}
	}

	// ---- Casos de uso con valores por defecto ----------------------------

	/// Registro abierto desde `IP_A`.
	pub async fn register_open(&self, body: &Value) -> Result<ClientInformation, DomainError> {
		self.register_as(IP_A, None, body).await
	}

	/// Registro con token Bearer desde `IP_A`.
	pub async fn register_with_token(
		&self,
		token: &str,
		body: &Value,
	) -> Result<ClientInformation, DomainError> {
		self.register_as(IP_A, Some(token), body).await
	}

	pub async fn register_as(
		&self,
		ip_addr: &str,
		token: Option<&str>,
		body: &Value,
	) -> Result<ClientInformation, DomainError> {
		self.register_raw(ip_addr, token, body.to_string().as_bytes())
			.await
	}

	pub async fn register_raw(
		&self,
		ip_addr: &str,
		token: Option<&str>,
		body: &[u8],
	) -> Result<ClientInformation, DomainError> {
		self.register
			.handle(RegisterClientCommand {
				body,
				bearer_token: token,
				client_ip: ip(ip_addr),
			})
			.await
	}

	pub async fn read(
		&self,
		client_id: &str,
		token: Option<&str>,
	) -> Result<ClientInformation, DomainError> {
		self.get
			.handle(GetClientConfigurationQuery {
				client_id,
				bearer_token: token,
			})
			.await
	}

	pub async fn put(
		&self,
		client_id: &str,
		token: Option<&str>,
		body: &Value,
	) -> Result<ClientInformation, DomainError> {
		self.update
			.handle(UpdateClientConfigurationCommand {
				client_id,
				bearer_token: token,
				body: body.to_string().as_bytes(),
			})
			.await
	}

	pub async fn remove(&self, client_id: &str, token: Option<&str>) -> Result<(), DomainError> {
		self.delete
			.handle(DeleteClientRegistrationCommand {
				client_id,
				bearer_token: token,
			})
			.await
	}

	/// Registra un cliente abierto válido y devuelve `(client_id, rat)`.
	pub async fn registered_client(&self, body: &Value) -> (String, String) {
		let info = self
			.register_open(body)
			.await
			.expect("el registro de preparación debe funcionar");
		credentials(&info)
	}

	// ---- Administración (por los handlers reales) --------------------------

	/// Emite, por `IssueInitialAccessToken`, un initial access token cuyo
	/// valor en claro es `value`, en el instante actual del reloj.
	pub async fn issue_token(&self, value: &str) -> InitialAccessTokenId {
		self.admin.issue_token(value).await
	}

	/// El administrador revoca un token sin usar (por su valor en claro).
	pub async fn revoke_token(&self, value: &str) {
		self.admin.revoke_token(value).await;
	}

	pub async fn suspend(&self, client_id: &str) {
		self.admin.suspend(client_id).await;
	}

	pub async fn reactivate(&self, client_id: &str) {
		self.admin.reactivate(client_id).await;
	}

	pub async fn revoke(&self, client_id: &str) {
		self.admin.revoke(client_id).await;
	}

	pub async fn promote(&self, client_id: &str) {
		self.admin.promote(client_id).await;
	}

	pub async fn demote(&self, client_id: &str) {
		self.admin.demote(client_id).await;
	}

	/// Rota el secreto como administrador y devuelve el nuevo valor.
	pub async fn rotate(&self, client_id: &str) -> String {
		self.admin.rotate(client_id).await
	}

	pub async fn verify(
		&self,
		client_id: &str,
		secret: &str,
	) -> Result<SecretVerification, DomainError> {
		self.admin.verify(client_id, secret).await
	}

	/// Transacciones abiertas hasta ahora (para comprobar que un rechazo no
	/// toca el almacén).
	pub fn begins(&self) -> usize {
		self.uow.begins()
	}

	/// Anota registros completados de una IP, como si ya hubieran ocurrido.
	pub async fn seed_completed_registrations(&self, ip_addr: &str, instants: &[Timestamp]) {
		seed_completed_registrations_in(&self.store, ip_addr, instants).await;
	}

	// ---- Lectura directa del almacén (solo para verificar) ------------------

	pub async fn token(&self, value: &str) -> InitialAccessToken {
		let hash = self.hasher.hash_token(value).expect("hash válido");
		let mut tx = self.store.begin().await.expect("transacción");
		tx.initial_access_tokens()
			.find_by_hash(&hash)
			.await
			.expect("consulta")
			.expect("el token existe")
	}

	pub async fn client(&self, client_id: &str) -> Option<Client> {
		let id = ClientId::parse(client_id).expect("client_id válido");
		let mut tx = self.store.begin().await.expect("transacción");
		tx.clients().get(&id).await.expect("consulta")
	}

	pub async fn client_count(&self) -> usize {
		self.store.list_clients().await.expect("consulta").len()
	}

	pub async fn completed_registrations(&self, ip_addr: &str) -> usize {
		let mut tx = self.store.begin().await.expect("transacción");
		tx.registration_attempts()
			.completed_since(ip(ip_addr), ts(0))
			.await
			.expect("consulta")
			.len()
	}

	pub async fn audit(&self) -> Vec<AuditEventView> {
		self.store.list_audit_events().await.expect("consulta")
	}

	pub async fn audit_types(&self) -> Vec<String> {
		self.audit()
			.await
			.into_iter()
			.map(|e| e.event_type)
			.collect()
	}

	pub fn advance(&self, secs: i64) {
		self.clock.advance_secs(secs);
	}
}

// ---- Preparación del almacén sin `Fixture` (para ganchos 'static) ----------

pub async fn seed_completed_registrations_in(
	store: &InMemoryStore,
	ip_addr: &str,
	instants: &[Timestamp],
) {
	let mut tx = store.begin().await.expect("transacción");
	for at in instants {
		tx.registration_attempts()
			.record_completed(ip(ip_addr), *at)
			.await
			.expect("anotar");
	}
	tx.commit().await.expect("confirmar");
}

// ---- Cuerpos de solicitud ------------------------------------------------

/// Metadatos mínimos válidos de un cliente web (método por defecto).
pub fn web_body() -> Value {
	json!({
		"redirect_uris": ["https://panel.ejemplo.co/callback"],
		"client_name": "Panel de flota",
	})
}

/// Cuerpo web con campos añadidos o reemplazados.
pub fn web_body_with(extra: Value) -> Value {
	merge(web_body(), extra)
}

/// App móvil pública (`native`, método `none`).
pub fn native_body() -> Value {
	json!({
		"application_type": "native",
		"token_endpoint_auth_method": "none",
		"redirect_uris": ["co.yimall.app:/callback"],
	})
}

/// Cliente máquina a máquina con secreto (necesita initial access token).
pub fn m2m_body() -> Value {
	json!({
		"grant_types": ["client_credentials"],
		"response_types": [],
		"token_endpoint_auth_method": "client_secret_basic",
		"client_name": "Bot de WhatsApp",
	})
}

/// Mezcla `extra` sobre `base`; un valor `null` en `extra` elimina la clave.
pub fn merge(mut base: Value, extra: Value) -> Value {
	let (Some(target), Value::Object(source)) = (base.as_object_mut(), extra) else {
		panic!("merge exige objetos JSON");
	};
	for (key, value) in source {
		if value.is_null() {
			target.remove(&key);
		} else {
			target.insert(key, value);
		}
	}
	base
}

// ---- Lectura de respuestas ------------------------------------------------

/// `(client_id, registration_access_token)` de una respuesta de registro.
pub fn credentials(info: &ClientInformation) -> (String, String) {
	let json = info.to_json();
	(
		json["client_id"].as_str().expect("client_id").to_owned(),
		json["registration_access_token"]
			.as_str()
			.expect("registration_access_token")
			.to_owned(),
	)
}

pub fn ok_json(result: Result<ClientInformation, DomainError>) -> Value {
	result.expect("se esperaba éxito").to_json()
}

// ---- Aserciones de error ----------------------------------------------------

#[track_caller]
pub fn assert_invalid_client_metadata<T: Debug>(result: Result<T, DomainError>) {
	match result {
		Err(error @ DomainError::InvalidArgument { .. }) => assert_eq!(
			error.argument_kind(),
			Some(identity_provider::shared_kernel::ArgumentKind::InvalidClientMetadata),
			"{error:?}"
		),
		other => panic!("se esperaba invalid_client_metadata, llegó {other:?}"),
	}
}

#[track_caller]
pub fn assert_invalid_redirect_uri<T: Debug>(result: Result<T, DomainError>) {
	match result {
		Err(error @ DomainError::InvalidArgument { .. }) => assert_eq!(
			error.argument_kind(),
			Some(identity_provider::shared_kernel::ArgumentKind::InvalidRedirectUri),
			"{error:?}"
		),
		other => panic!("se esperaba invalid_redirect_uri, llegó {other:?}"),
	}
}

#[track_caller]
pub fn assert_invalid_software_statement<T: Debug>(result: Result<T, DomainError>) {
	match result {
		Err(error @ DomainError::InvalidArgument { .. }) => assert_eq!(
			error.argument_kind(),
			Some(identity_provider::shared_kernel::ArgumentKind::InvalidSoftwareStatement),
			"{error:?}"
		),
		other => panic!("se esperaba invalid_software_statement, llegó {other:?}"),
	}
}

#[track_caller]
pub fn assert_unauthenticated<T: Debug, E: Into<AdminError>>(result: Result<T, E>) {
	let result = result.map_err(Into::into);
	assert!(
		matches!(result, Err(AdminError::Unauthenticated)),
		"se esperaba Unauthenticated (401), llegó {result:?}"
	);
}

#[track_caller]
pub fn assert_forbidden<T: Debug, E: Into<AdminError>>(result: Result<T, E>) {
	let result = result.map_err(Into::into);
	assert!(
		matches!(result, Err(AdminError::Forbidden)),
		"se esperaba Forbidden (403), llegó {result:?}"
	);
}

#[track_caller]
pub fn assert_not_found<T: Debug, E: Into<AdminError>>(result: Result<T, E>) {
	let result = result.map_err(Into::into);
	assert!(
		matches!(result, Err(AdminError::NotFound)),
		"se esperaba NotFound (404), llegó {result:?}"
	);
}

#[track_caller]
pub fn assert_conflict<T: Debug, E: Into<AdminError>>(result: Result<T, E>) {
	let result = result.map_err(Into::into);
	assert!(
		matches!(result, Err(AdminError::InvalidStateTransition)),
		"se esperaba Conflict (409), llegó {result:?}"
	);
}

#[track_caller]
pub fn assert_unavailable<T: Debug, E: Into<AdminError>>(result: Result<T, E>) {
	let result = result.map_err(Into::into);
	assert!(
		matches!(result, Err(AdminError::Unavailable(_))),
		"se esperaba Unavailable, llegó {result:?}"
	);
}

/// Devuelve los segundos de `Retry-After`.
#[track_caller]
pub fn assert_rate_limited<T: Debug>(result: Result<T, DomainError>) -> u64 {
	match result {
		Err(DomainError::RateLimited { retry_after_secs }) => retry_after_secs,
		other => panic!("se esperaba RateLimited (429), llegó {other:?}"),
	}
}

/// Conjunto de scopes de un campo `scope` (separado por espacios).
pub fn scope_set(json: &Value) -> Vec<String> {
	let mut scopes: Vec<String> = json["scope"]
		.as_str()
		.unwrap_or_default()
		.split_whitespace()
		.map(str::to_owned)
		.collect();
	scopes.sort();
	scopes
}
