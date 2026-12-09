//! Composition root de la librería: cablea los adaptadores con los casos de
//! uso y el router, y sirve la aplicación solo con TLS.
//!
//! `main.rs` solo lee la configuración y llama a [`serve`]; toda la lógica de
//! cableado vive aquí para poder probarla sin abrir un socket.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use thiserror::Error;

use crate::client_registry::application::ports::{
	AdminAuthenticator, AlgorithmCatalogPort, Clock, EventPublisher, JwksFetcher, SecretGenerator,
	SecretHasher, UnitOfWork,
};
use crate::client_registry::application::queries::ClientQueries;
use crate::client_registry::application::{
	DeleteClientRegistration, DemoteClient, GetClientConfiguration, GetClientDetail,
	IssueInitialAccessToken, ListAuditEvents, ListClients, PromoteClient, ReactivateClient,
	RegisterClient, RegistryConfig, RevokeClient, RevokeInitialAccessToken,
	RotateClientSecretByAdmin, SuspendClient, UpdateClientConfiguration,
};
use crate::client_registry::infrastructure::NoopEventPublisher;
use crate::client_registry::infrastructure::admin_auth::StaticTokenAdminAuthenticator;
use crate::client_registry::infrastructure::config::AppConfig;
use crate::client_registry::infrastructure::crypto::{
	OsSecretGenerator, Sha256SecretHasher, SystemClock,
};
use crate::client_registry::infrastructure::jwks_http::{HttpJwksFetcher, JwksHttpConfig};
use crate::client_registry::infrastructure::key_management_acl::{
	ClientRegistryDiscoveryContributor, InProcessAlgorithmCatalog,
};
use crate::client_registry::infrastructure::memory::InMemoryStore;
use crate::client_registry::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresClientQueries, PostgresUnitOfWork, StorageInitError,
	connect_pool_from_url, migrate,
};
use crate::client_registry::interface::http::{AppState, build_router};
use crate::key_management::application::ports::{
	AdminAuthenticator as KeyAdminAuthenticator, Clock as KeyClock, DiscoveryContributor,
	JoseCrypto, KeyGenerator, KeyMaterialQueries, UnitOfWork as KeyUnitOfWork,
};
use crate::key_management::application::{
	AdminKeyQueries, AlgorithmCatalog, BootstrapKeys, BootstrapOutcome, Custody,
	DecryptRequestObject, DegradedReason, DiscoveryComposer, GetAlgorithmCatalog, KeyInventory,
	KeyQueries, POLL_INTERVAL, PublishedJwks, RequiredContexts, RevokeKey, RotateAlgorithm,
	RotationScheduler, SignPayload,
};
use crate::key_management::infrastructure::admin_auth::StaticTokenAdminAuthenticator as KeyStaticTokenAdmin;
use crate::key_management::infrastructure::config::{KeyConfigError, KeyManagementConfig};
use crate::key_management::infrastructure::crypto::{
	RustCryptoJose, RustCryptoKeyGenerator, SystemClock as KeySystemClock,
};
use crate::key_management::infrastructure::memory::InMemoryStore as KeyInMemoryStore;
use crate::key_management::infrastructure::postgres::{
	self as key_postgres, PostgresKeyQueries, PostgresUnitOfWork as KeyPostgresUnitOfWork,
};
use crate::key_management::infrastructure::{SchedulerHandle, spawn_rotation_scheduler};
use crate::key_management::interface::http::{self as key_http, KeyHttpState};
use crate::outbox::{
	DEFAULT_POLL_INTERVAL as OUTBOX_POLL_INTERVAL, OutboxRelay, OutboxStore, RelayHandle,
	SubscriberRegistry, spawn_relay,
};
use crate::shared_kernel::DomainError;

/// Los adaptadores que implementan los puertos de la aplicación. Cambiar de
/// almacenamiento (en memoria, PostgreSQL) es cambiar `unit_of_work` y
/// `queries`; la configuración elige con `IDP_DATABASE_URL`.
pub struct Adapters {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	pub queries: Arc<dyn ClientQueries>,
	pub hasher: Arc<dyn SecretHasher>,
	pub generator: Arc<dyn SecretGenerator>,
	pub clock: Arc<dyn Clock>,
	pub jwks_fetcher: Arc<dyn JwksFetcher>,
	pub publisher: Arc<dyn EventPublisher>,
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// Catálogo de algoritmos de `key-management` (ACL, FR-030): fuente de
	/// la `AlgorithmPolicy`.
	pub algorithm_catalog: Arc<dyn AlgorithmCatalogPort>,
}

impl Adapters {
	/// Almacenamiento en memoria (se pierde al reiniciar: solo desarrollo y
	/// pruebas), SHA-256, generador del SO, reloj del sistema, `JwksFetcher`
	/// HTTP estricto y administrador con token estático (D-19).
	pub fn in_memory(config: &AppConfig) -> Self {
		let store = InMemoryStore::new();
		Self::with_storage(config, Arc::new(store.clone()), Arc::new(store))
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(config: &AppConfig, pool: PgPool) -> Self {
		Self::with_storage(
			config,
			Arc::new(PostgresUnitOfWork::new(pool.clone())),
			Arc::new(PostgresClientQueries::new(pool)),
		)
	}

	/// Elige el almacenamiento según la configuración (T6): con
	/// `IDP_DATABASE_URL` abre el pool PostgreSQL y **aplica las migraciones**;
	/// si no puede, devuelve el error y el arranque falla (no se cae a
	/// memoria en silencio). Sin ella usa memoria y lo avisa por stderr.
	///
	pub async fn from_config(config: &AppConfig) -> Result<Self, StorageInitError> {
		Self::from_config_with(config, PoolSettings::default()).await
	}

	/// Como [`Adapters::from_config`] con los parámetros del pool dados.
	pub async fn from_config_with(
		config: &AppConfig,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		match config.database_url.as_deref() {
			Some(url) => {
				let pool = connect_pool_from_url(url, settings).await?;
				migrate(&pool).await?;
				Ok(Self::postgres(config, pool))
			}
			None => {
				eprintln!(
					"identity-provider: almacenamiento volátil: solo desarrollo \
					 (sin IDP_DATABASE_URL los datos se pierden al reiniciar)"
				);
				Ok(Self::in_memory(config))
			}
		}
	}

	fn with_storage(
		config: &AppConfig,
		unit_of_work: Arc<dyn UnitOfWork>,
		queries: Arc<dyn ClientQueries>,
	) -> Self {
		Self {
			unit_of_work,
			queries,
			hasher: Arc::new(Sha256SecretHasher),
			generator: Arc::new(OsSecretGenerator),
			clock: Arc::new(SystemClock),
			jwks_fetcher: Arc::new(HttpJwksFetcher::new(JwksHttpConfig::default())),
			publisher: Arc::new(NoopEventPublisher),
			admin_authenticator: Arc::new(StaticTokenAdminAuthenticator::new(
				config.admin_token.as_deref(),
			)),
			algorithm_catalog: Arc::new(InProcessAlgorithmCatalog::default()),
		}
	}
}

/// Los adaptadores de `key-management`. Cada contexto es dueño de su
/// almacenamiento: abre su propio pool sobre el esquema `idp_key_management`
/// y aplica sus propias migraciones (ADR-002). La URL de la base es la misma
/// (`IDP_DATABASE_URL`); sin ella usa memoria, como `client-registry`.
pub struct KeyManagementAdapters {
	pub unit_of_work: Arc<dyn KeyUnitOfWork>,
	pub queries: Arc<dyn KeyQueries>,
	/// Lectura del material privado cifrado (firma y descifrado).
	pub material: Arc<dyn KeyMaterialQueries>,
	/// Lado del relay del *outbox* del contexto (ADR-004).
	pub outbox: Arc<dyn OutboxStore>,
	/// Suscriptores del *outbox*, registrados de forma estática por tipo de
	/// evento al arranque (ADR-004). Hoy vacío: ningún contexto suscriptor
	/// existe todavía y las filas permanecen pendientes hasta que alguno se
	/// registre (por ejemplo `audit-and-security`, FR-042).
	pub subscribers: SubscriberRegistry,
	pub generator: Arc<dyn KeyGenerator>,
	pub clock: Arc<dyn KeyClock>,
	pub crypto: Arc<dyn JoseCrypto>,
	pub custody: Custody,
	/// Autenticación de la API de administración de claves (ACL, decisión
	/// 7). Por defecto, cerrada: deniega todo hasta configurar un token.
	pub admin_authenticator: Arc<dyn KeyAdminAuthenticator>,
}

impl KeyManagementAdapters {
	/// Autentica la API de administración con el token estático
	/// `IDP_ADMIN_TOKEN` (adaptador provisional; desviación de FR-039). Sin
	/// token (`None` o vacío) la API deniega todo.
	pub fn with_admin_token(mut self, token: Option<&str>) -> Self {
		self.admin_authenticator = Arc::new(KeyStaticTokenAdmin::new(token));
		self
	}

	/// Almacenamiento en memoria (solo desarrollo y pruebas).
	pub fn in_memory(key_config: &KeyManagementConfig) -> Self {
		let store = KeyInMemoryStore::new();
		let outbox = Arc::new(store.outbox());
		Self::with_storage(
			key_config,
			Arc::new(store.clone()),
			Arc::new(store.clone()),
			Arc::new(store),
			outbox,
		)
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(key_config: &KeyManagementConfig, pool: key_postgres::PgPool) -> Self {
		let queries = Arc::new(PostgresKeyQueries::new(pool.clone()));
		Self::with_storage(
			key_config,
			Arc::new(KeyPostgresUnitOfWork::new(pool.clone())),
			queries.clone(),
			queries,
			Arc::new(key_postgres::PostgresOutboxStore::new(pool)),
		)
	}

	/// Como [`Adapters::from_config`]: con `IDP_DATABASE_URL` abre el pool y
	/// **aplica las migraciones** (si falla, el arranque falla); sin ella usa
	/// memoria y lo avisa por stderr.
	pub async fn from_config(
		config: &AppConfig,
		key_config: &KeyManagementConfig,
	) -> Result<Self, key_postgres::StorageInitError> {
		match config.database_url.as_deref() {
			Some(url) => {
				let pool =
					key_postgres::connect_pool_from_url(url, key_postgres::PoolSettings::default())
						.await?;
				key_postgres::migrate(&pool).await?;
				Ok(
					Self::postgres(key_config, pool)
						.with_admin_token(config.admin_token.as_deref()),
				)
			}
			None => {
				eprintln!(
					"identity-provider: key-management con almacenamiento volátil: solo \
					 desarrollo (sin IDP_DATABASE_URL las claves se pierden al reiniciar)"
				);
				Ok(Self::in_memory(key_config).with_admin_token(config.admin_token.as_deref()))
			}
		}
	}

	fn with_storage(
		key_config: &KeyManagementConfig,
		unit_of_work: Arc<dyn KeyUnitOfWork>,
		queries: Arc<dyn KeyQueries>,
		material: Arc<dyn KeyMaterialQueries>,
		outbox: Arc<dyn OutboxStore>,
	) -> Self {
		Self {
			unit_of_work,
			queries,
			material,
			outbox,
			subscribers: SubscriberRegistry::new(),
			generator: Arc::new(RustCryptoKeyGenerator),
			clock: Arc::new(KeySystemClock),
			crypto: Arc::new(RustCryptoJose),
			custody: key_config.custody(),
			admin_authenticator: Arc::new(KeyStaticTokenAdmin::new(None)),
		}
	}
}

/// `key-management` ya arrancado: el inventario consultable y el resultado
/// del arranque (claves generadas o modo degradado).
///
/// Los puertos de entrada en proceso para otros contextos:
/// [`KeyManagement::signer`] (US-004, FR-040) y [`KeyManagement::decryptor`]
/// (US-005) para `authorization` y `audit-and-security`, y
/// [`KeyManagement::catalog`] (US-011) para `client-registry`. En modo
/// degradado (FR-033) firma y descifrado rechazan con
/// `KeyOperationError::CustodyUnavailable`.
pub struct KeyManagement {
	pub inventory: KeyInventory,
	pub outcome: BootstrapOutcome,
	pub signer: Arc<SignPayload>,
	pub decryptor: Arc<DecryptRequestObject>,
	pub catalog: GetAlgorithmCatalog,
	jwks: Arc<PublishedJwks>,
	admin_queries: Arc<AdminKeyQueries>,
	rotate: Arc<RotateAlgorithm>,
	revoke: Arc<RevokeKey>,
	scheduler: Arc<RotationScheduler>,
	outbox: Arc<dyn OutboxStore>,
	relay: Arc<OutboxRelay>,
}

impl KeyManagement {
	/// Ejecuta el arranque del inventario (US-001, FR-003, FR-033): con la
	/// clave maestra válida garantiza una clave activa por algoritmo; sin
	/// ella, o si no descifra lo guardado, arranca en modo degradado.
	///
	/// No arranca el programador de rotación: lo hace
	/// [`KeyManagement::spawn_rotation_scheduler`], que `serve` llama tras
	/// el arranque.
	pub async fn start(adapters: KeyManagementAdapters) -> Result<Self, DomainError> {
		let KeyManagementAdapters {
			unit_of_work,
			queries,
			material,
			outbox,
			subscribers,
			generator,
			clock,
			crypto,
			custody,
			admin_authenticator,
		} = adapters;
		let relay_clock = clock.clone();
		let relay = Arc::new(OutboxRelay::new(
			outbox.clone(),
			subscribers,
			Arc::new(move || relay_clock.now()),
		));
		let outcome = BootstrapKeys::new(
			unit_of_work.clone(),
			queries.clone(),
			generator.clone(),
			custody.clone(),
			clock.clone(),
		)
		.run()
		.await?;
		// Con la clave maestra que no descifra lo guardado la custodia no
		// sirve aunque la clave sea válida (FR-033): firma, descifrado,
		// rotación y administración la ven como no disponible.
		let custody = match &outcome {
			BootstrapOutcome::Ready { .. } => custody,
			BootstrapOutcome::Degraded(reason) => Custody::Unavailable(*reason),
		};
		Ok(Self {
			inventory: KeyInventory::new(queries.clone()),
			outcome,
			signer: Arc::new(SignPayload::new(
				material.clone(),
				queries.clone(),
				custody.clone(),
				crypto.clone(),
			)),
			decryptor: Arc::new(DecryptRequestObject::new(material, custody.clone(), crypto)),
			catalog: GetAlgorithmCatalog::new(),
			jwks: Arc::new(PublishedJwks::new(queries.clone())),
			admin_queries: Arc::new(AdminKeyQueries::new(
				admin_authenticator.clone(),
				queries.clone(),
			)),
			rotate: Arc::new(RotateAlgorithm::new(
				admin_authenticator.clone(),
				unit_of_work.clone(),
				queries.clone(),
				generator.clone(),
				custody.clone(),
				clock.clone(),
			)),
			revoke: Arc::new(RevokeKey::new(
				admin_authenticator,
				unit_of_work.clone(),
				queries.clone(),
				generator.clone(),
				custody.clone(),
				clock.clone(),
			)),
			scheduler: Arc::new(RotationScheduler::new(
				unit_of_work,
				queries,
				generator,
				custody,
				clock,
			)),
			outbox,
			relay,
		})
	}

	/// Arranca la tarea del programador de rotación de esta instancia:
	/// sondeo fijo de 60 s ([`POLL_INTERVAL`]; en pruebas se inyecta otro).
	/// `None` en modo degradado: sin custodia no se genera, activa ni rota
	/// nada (FR-033). Hay que llamar a [`SchedulerHandle::shutdown`] al
	/// apagar.
	pub fn spawn_rotation_scheduler(&self, interval: Duration) -> Option<SchedulerHandle> {
		spawn_rotation_scheduler(self.scheduler.clone(), interval)
	}

	/// Arranca la tarea del relay del *outbox* de esta instancia (ADR-004):
	/// entrega los eventos de FR-042 a los suscriptores registrados. No
	/// depende de la custodia: corre también en modo degradado. Hay que
	/// llamar a [`RelayHandle::shutdown`] al apagar.
	pub fn spawn_outbox_relay(&self, interval: Duration) -> RelayHandle {
		spawn_relay(self.relay.clone(), interval)
	}

	/// El relay de esta instancia, para sondearlo a mano (pruebas).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		self.relay.clone()
	}

	/// El *outbox* del contexto (inspección y pruebas).
	pub fn outbox_store(&self) -> Arc<dyn OutboxStore> {
		self.outbox.clone()
	}

	/// El programador de esta instancia, para sondearlo a mano (pruebas).
	pub fn rotation_scheduler(&self) -> Arc<RotationScheduler> {
		self.scheduler.clone()
	}

	/// Estado del router HTTP (publicación y administración). Los
	/// `contributors` aportan los campos de los demás contextos (FR-029,
	/// FR-041); un contexto requerido cuyo contributor no entrega cuenta como
	/// «nunca entregó» (FR-038) y el documento responde 503. Solo
	/// `client-registry` es requerido hoy (decisión 18).
	pub fn http_state(
		&self,
		issuer: &str,
		contributors: Vec<Arc<dyn DiscoveryContributor>>,
		max_body_bytes: usize,
	) -> KeyHttpState {
		KeyHttpState {
			jwks: self.jwks.clone(),
			discovery: Arc::new(DiscoveryComposer::new(
				issuer,
				AlgorithmCatalog::mvp(),
				contributors,
				RequiredContexts::mvp(),
			)),
			admin_queries: self.admin_queries.clone(),
			rotate: self.rotate.clone(),
			revoke: self.revoke.clone(),
			max_body_bytes,
		}
	}

	/// Descripción del estado de la custodia para el arranque (sin secretos).
	pub fn custody_summary(&self) -> String {
		match &self.outcome {
			BootstrapOutcome::Ready { generated } => {
				format!("custodia activa, {} claves generadas", generated.len())
			}
			BootstrapOutcome::Degraded(DegradedReason::MasterKeyMissing) => {
				"modo degradado: falta IDP_KEY_MASTER_KEY".to_owned()
			}
			BootstrapOutcome::Degraded(DegradedReason::MasterKeyInvalid) => {
				"modo degradado: IDP_KEY_MASTER_KEY no es una clave válida".to_owned()
			}
			BootstrapOutcome::Degraded(DegradedReason::MasterKeyRejected) => {
				"modo degradado: la clave maestra no descifra el material guardado".to_owned()
			}
		}
	}
}

/// Router con los adaptadores **en memoria** (pruebas y desarrollo); no
/// mira `IDP_DATABASE_URL`: para elegir el almacenamiento por configuración
/// usa [`Adapters::from_config`] y [`build_app_with`].
pub fn build_app(config: &AppConfig) -> Router {
	build_app_with(config, Adapters::in_memory(config))
}

/// Router con los adaptadores dados (las pruebas inyectan los suyos).
pub fn build_app_with(config: &AppConfig, adapters: Adapters) -> Router {
	let Adapters {
		unit_of_work: uow,
		queries,
		hasher,
		generator,
		clock,
		jwks_fetcher,
		publisher,
		admin_authenticator: auth,
		algorithm_catalog,
	} = adapters;
	// La política de algoritmos sale del catálogo de key-management (FR-030).
	let registry = Arc::new(
		RegistryConfig::new(config.registration_endpoint.clone())
			.with_algorithm_catalog(algorithm_catalog.as_ref()),
	);

	let state = AppState {
		register: Arc::new(RegisterClient::new(
			uow.clone(),
			hasher.clone(),
			generator.clone(),
			clock.clone(),
			jwks_fetcher.clone(),
			publisher.clone(),
			registry.clone(),
		)),
		get_configuration: Arc::new(GetClientConfiguration::new(
			uow.clone(),
			hasher.clone(),
			registry.clone(),
		)),
		update_configuration: Arc::new(UpdateClientConfiguration::new(
			uow.clone(),
			hasher.clone(),
			generator.clone(),
			clock.clone(),
			jwks_fetcher,
			publisher.clone(),
			registry.clone(),
		)),
		delete_registration: Arc::new(DeleteClientRegistration::new(
			uow.clone(),
			hasher.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		issue_initial_token: Arc::new(IssueInitialAccessToken::new(
			auth.clone(),
			uow.clone(),
			hasher.clone(),
			generator.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		revoke_initial_token: Arc::new(RevokeInitialAccessToken::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		list_clients: Arc::new(ListClients::new(auth.clone(), queries.clone())),
		get_client_detail: Arc::new(GetClientDetail::new(auth.clone(), queries.clone())),
		suspend_client: Arc::new(SuspendClient::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		reactivate_client: Arc::new(ReactivateClient::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		revoke_client: Arc::new(RevokeClient::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
		)),
		promote_client: Arc::new(PromoteClient::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
			registry.clone(),
		)),
		demote_client: Arc::new(DemoteClient::new(
			auth.clone(),
			uow.clone(),
			clock.clone(),
			publisher.clone(),
			registry,
		)),
		rotate_secret: Arc::new(RotateClientSecretByAdmin::new(
			auth.clone(),
			uow,
			hasher,
			generator,
			clock,
			publisher,
		)),
		list_audit_events: Arc::new(ListAuditEvents::new(auth, queries)),
		max_body_bytes: config.max_body_bytes,
	};
	build_router(state)
}

/// Router completo: `client-registry` más `key-management` (publicación:
/// `/jwks.json`, `/.well-known/openid-configuration`,
/// `/.well-known/ssf-configuration`; y la API de administración
/// `/admin/keys…`, `/admin/key-events`). Solo `client-registry` aporta
/// campos al descubrimiento (`registration_endpoint`); `authorization` y
/// `audit-and-security` aún no existen y no cuentan como requeridos
/// (decisión 18): el documento OpenID sale con los campos de
/// `client-registry` y el de SSF, sin contributor que aporte campos, responde
/// 404 (decisión 23).
pub fn build_app_with_keys(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
) -> Router {
	let contributors: Vec<Arc<dyn DiscoveryContributor>> = vec![Arc::new(
		ClientRegistryDiscoveryContributor::new(config.registration_endpoint.clone()),
	)];
	let key_router = key_http::build_router(key_management.http_state(
		issuer,
		contributors,
		config.max_body_bytes,
	));
	build_app_with(config, adapters).merge(key_router)
}

/// Fallo al arrancar o al servir.
#[derive(Debug, Error)]
pub enum ServeError {
	/// El certificado o la clave TLS no se pudieron leer o no son válidos.
	#[error("no se pudo cargar el certificado o la clave TLS: {0}")]
	Tls(#[source] io::Error),
	/// El servidor terminó con un error.
	#[error("el servidor terminó con un error: {0}")]
	Serve(#[source] io::Error),
	/// No se pudo preparar el almacenamiento (conexión o migraciones).
	#[error("no se pudo preparar el almacenamiento: {0}")]
	Storage(#[source] StorageInitError),
	/// No se pudo preparar el almacenamiento de `key-management`.
	#[error("no se pudo preparar el almacenamiento de key-management: {0}")]
	KeyStorage(#[source] key_postgres::StorageInitError),
	/// `IDP_ISSUER` falta o no es válido.
	#[error("configuración de key-management inválida: {0}")]
	KeyConfig(#[source] KeyConfigError),
	/// Falló el arranque del inventario de claves.
	#[error("falló el arranque de key-management: {0}")]
	KeyBootstrap(#[source] DomainError),
}

/// Sirve la aplicación **solo con TLS** (NFR-004, D-22): rustls con el
/// proveedor criptográfico `ring`. Sin certificado válido no arranca y no
/// hay un puerto en claro. Los mensajes no incluyen secretos.
pub async fn serve(config: AppConfig) -> Result<(), ServeError> {
	let tls = RustlsConfig::from_pem_file(&config.tls_cert_path, &config.tls_key_path)
		.await
		.map_err(ServeError::Tls)?;
	// `IDP_ISSUER` es obligatoria: sin ella no hay `jwks_uri` ni descubrimiento.
	let key_config = KeyManagementConfig::from_env();
	let issuer = key_config
		.issuer()
		.map_err(ServeError::KeyConfig)?
		.to_owned();
	// Si la base no responde o las migraciones fallan, no arranca.
	let adapters = Adapters::from_config(&config)
		.await
		.map_err(ServeError::Storage)?;
	// `key-management`: la clave maestra ausente o inválida no impide
	// arrancar (FR-033); un fallo de almacenamiento o de generación, sí.
	let key_adapters = KeyManagementAdapters::from_config(&config, &key_config)
		.await
		.map_err(ServeError::KeyStorage)?;
	let key_management = KeyManagement::start(key_adapters)
		.await
		.map_err(ServeError::KeyBootstrap)?;
	let app = build_app_with_keys(&config, adapters, &key_management, &issuer);
	// Programador de rotación (US-006, US-007): una tarea por instancia.
	let rotation = key_management.spawn_rotation_scheduler(POLL_INTERVAL);
	// Relay del outbox (ADR-004): una tarea por instancia.
	let relay = key_management.spawn_outbox_relay(OUTBOX_POLL_INTERVAL);
	println!(
		"identity-provider: key-management: {}",
		key_management.custody_summary()
	);
	println!(
		"identity-provider: escuchando solo con TLS en {} (administración: {}; almacenamiento: {})",
		config.bind_addr,
		if config.admin_token.is_some() {
			"habilitada"
		} else {
			"deshabilitada, sin IDP_ADMIN_TOKEN"
		},
		if config.database_url.is_some() {
			"PostgreSQL"
		} else {
			"memoria volátil"
		}
	);
	let served = axum_server::bind_rustls(config.bind_addr, tls)
		.serve(app.into_make_service_with_connect_info::<SocketAddr>())
		.await
		.map_err(ServeError::Serve);
	// Apagado ordenado: el sondeo en curso termina y la tarea se detiene.
	if let Some(rotation) = rotation {
		rotation.shutdown().await;
	}
	relay.shutdown().await;
	served
}
