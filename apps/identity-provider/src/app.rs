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
use axum_server::Handle;
use axum_server::tls_rustls::RustlsConfig;
use thiserror::Error;

mod authorization;
mod consent;
mod health;
mod lifecycle;
mod telemetry;

use lifecycle::{TASKS_TIMEOUT, termination_signal};

pub use authorization::{
	AUTHORIZATION_MAINTENANCE_INTERVAL_VAR, Authorization, AuthorizationInitError,
	DEFAULT_AUTHORIZATION_MAINTENANCE_INTERVAL,
};
pub use consent::ConsentAndGrants;
pub use health::{InMemoryProbe, StorageProbe, health_router};
pub use lifecycle::{
	DEV_MODE_VAR, DRAIN_TIMEOUT, EnvironmentError, check_database_url, check_environment, drain_on,
};
pub use telemetry::{
	LOG_FORMAT_VAR, LOG_LEVEL_VAR, LogConfig, LogError, LogFormat, init_logs, log_subscriber,
	with_request_logs,
};

use crate::audit_and_security::application::{ClientLifecycleTypes, TransmitterMetadata};
use crate::audit_and_security::domain::{OriginContext, TrustedProxies};
use crate::audit_and_security::infrastructure::key_management_acl::KeyManagementSetSigner;
use crate::audit_and_security::infrastructure::postgres::{
	self as audit_postgres, StorageInitError as AuditStorageInitError,
};
use crate::audit_and_security::infrastructure::{
	AuditAdapters, AuditBackground, AuditConfig, AuditConfigError, BackgroundIntervals,
	DeferredSetSigner,
};
use crate::audit_and_security::interface::http as audit_http;
use crate::authentication::application::EmailDeliveries;
use crate::authentication::application::ports::Clock as AuthnClock;
use crate::authentication::infrastructure::memory::InMemoryAuthorization;
use crate::authentication::infrastructure::postgres::{
	self as authn_postgres, StorageInitError as AuthnStorageInitError,
};
use crate::authentication::infrastructure::{
	AuthenticationAdapters, AuthnBackground, AuthnConfig, AuthnConfigError, IdentityAccountsAcl,
	IdentityFactorUseCases, IdentityRecoveryAcl, IdentitySecondFactorsAcl,
	SmtpEmailSender as AuthnSmtpEmailSender, spawn_session_maintenance,
};
use crate::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, InvalidOrigin, build_router_guarding_sign_in,
};
use crate::authorization::interface::AuthorizationDiscoveryContributor;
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
use crate::client_registry::infrastructure::config::{AppConfig, DatabaseContext};
use crate::client_registry::infrastructure::crypto::{
	OsSecretGenerator, Sha256SecretHasher, SystemClock,
};
use crate::client_registry::infrastructure::jwks_http::{HttpJwksFetcher, JwksHttpConfig};
use crate::client_registry::infrastructure::key_management_acl::{
	ClientRegistryDiscoveryContributor, InProcessAlgorithmCatalog,
};
use crate::client_registry::infrastructure::memory::InMemoryStore;
use crate::client_registry::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresClientQueries, PostgresOutboxStore, PostgresUnitOfWork,
	StorageInitError, connect_pool_from_url, migrate,
};
use crate::client_registry::interface::http::{
	AppState, build_router,
	build_router_guarding_register as build_registry_router_guarding_register,
};
use crate::identity_and_accounts::application::{
	AccountNoticeSubscriber, FirstAdministratorError, PasswordChangeSubscriber,
};
use crate::identity_and_accounts::infrastructure::leaked_probe_acl::ProbedLeakedPasswords;
use crate::identity_and_accounts::infrastructure::notices_acl::{
	AuthenticationAccountNotices, AuthorizationAccountNotices, ConsentAccountNotices,
};
use crate::identity_and_accounts::infrastructure::postgres::{
	self as identity_postgres, StorageInitError as IdentityStorageInitError,
};
use crate::identity_and_accounts::infrastructure::{
	Argon2Settings, Argon2SettingsError, Argon2idPasswordHasher, HousekeepingConfigError,
	IdentityAdapters, IdentityBackground, SmtpEmailSender as IdentitySmtpEmailSender, TotpKeyError,
	housekeeping_interval_from_lookup, spawn_housekeeping,
};
use crate::identity_and_accounts::infrastructure::{InvalidLegalUrl, legal_documents_from_lookup};
use crate::identity_and_accounts::interface::http::build_router_guarding_register;
use crate::key_management::application::ports::{
	AdminAuthenticator as KeyAdminAuthenticator, Clock as KeyClock, DiscoveryContext,
	DiscoveryContributor, JoseCrypto, KeyGenerator, KeyMaterialQueries,
	UnitOfWork as KeyUnitOfWork,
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
use crate::smtp::{SMTP_URL_VAR, SmtpConfigError, SmtpMailer};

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
	/// Lado del relay del *outbox* del contexto (FR-102, ADR-004).
	pub outbox: Arc<dyn OutboxStore>,
	/// Suscriptores del *outbox*, registrados de forma estática por tipo de
	/// evento al arranque (ADR-004).
	pub subscribers: SubscriberRegistry,
	/// Lo que consulta `/health/ready` (OP-004).
	pub storage_probe: Arc<dyn StorageProbe>,
}

impl Adapters {
	/// Almacenamiento en memoria (se pierde al reiniciar: solo desarrollo y
	/// pruebas), SHA-256, generador del SO, reloj del sistema, `JwksFetcher`
	/// HTTP estricto y administrador con token estático (D-19).
	pub fn in_memory(config: &AppConfig) -> Self {
		let store = InMemoryStore::new();
		let outbox = Arc::new(store.outbox());
		Self::with_storage(
			config,
			Arc::new(store.clone()),
			Arc::new(store),
			outbox,
			Arc::new(InMemoryProbe),
		)
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(config: &AppConfig, pool: PgPool) -> Self {
		Self::with_storage(
			config,
			Arc::new(PostgresUnitOfWork::new(pool.clone())),
			Arc::new(PostgresClientQueries::new(pool.clone())),
			Arc::new(PostgresOutboxStore::new(pool.clone())),
			Arc::new(pool),
		)
	}

	/// Elige el almacenamiento según la configuración (T6): con
	/// `IDP_DATABASE_URL` abre el pool PostgreSQL y **aplica las migraciones**;
	/// si no puede, devuelve el error y el arranque falla (no se cae a
	/// memoria en silencio). Sin ella usa memoria y lo avisa por stderr.
	///
	pub async fn from_config(config: &AppConfig) -> Result<Self, StorageInitError> {
		let settings = PoolSettings {
			max_size: config.context_databases.pool_size,
			..PoolSettings::default()
		};
		Self::from_config_with(config, settings).await
	}

	/// Como [`Adapters::from_config`] con los parámetros del pool dados.
	pub async fn from_config_with(
		config: &AppConfig,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		match config.database_url_of(DatabaseContext::ClientRegistry) {
			Some(url) => {
				let pool = connect_pool_from_url(url, settings).await?;
				migrate(&pool).await?;
				Ok(Self::postgres(config, pool))
			}
			None => {
				tracing::warn!(
					"almacenamiento volátil: solo desarrollo \
					 (sin IDP_DATABASE_URL los datos se pierden al reiniciar)"
				);
				Ok(Self::in_memory(config))
			}
		}
	}

	/// El relay del *outbox* del contexto hacia los suscriptores ya
	/// registrados (FR-102, ADR-004).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		let clock = self.clock.clone();
		Arc::new(OutboxRelay::new(
			self.outbox.clone(),
			self.subscribers.clone(),
			Arc::new(move || clock.now()),
		))
	}

	fn with_storage(
		config: &AppConfig,
		unit_of_work: Arc<dyn UnitOfWork>,
		queries: Arc<dyn ClientQueries>,
		outbox: Arc<dyn OutboxStore>,
		storage_probe: Arc<dyn StorageProbe>,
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
			outbox,
			subscribers: SubscriberRegistry::new(),
			storage_probe,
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
		match config.database_url_of(DatabaseContext::KeyManagement) {
			Some(url) => {
				let pool = key_postgres::connect_pool_from_url(
					url,
					key_postgres::PoolSettings {
						max_size: config.context_databases.pool_size,
						..key_postgres::PoolSettings::default()
					},
				)
				.await?;
				key_postgres::migrate(&pool).await?;
				Ok(
					Self::postgres(key_config, pool)
						.with_admin_token(config.admin_token.as_deref()),
				)
			}
			None => {
				tracing::warn!(
					"key-management con almacenamiento volátil: solo \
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

/// Ruta con la que se monta la consulta de la auditoría propia de
/// `audit-and-security` en la aplicación completa: `client-registry` ya sirve
/// `GET /admin/audit-events` (su propia auditoría) y el router no admite dos
/// rutas iguales. Ver «Dudas de la SPEC» de T-07.
pub const AUDIT_SECURITY_EVENTS_PATH: &str = "/admin/security-audit-events";

/// `audit-and-security` listo para cablear: sus adaptadores (PostgreSQL con
/// `IDP_DATABASE_URL`, esquema `idp_audit_and_security`, o memoria), la
/// firma diferida de SETs y los intervalos de sus tareas periódicas.
///
/// La firma de SETs usa a `key-management`, que arranca **después** de
/// registrar el suscriptor del outbox: por eso se conecta con
/// [`AuditSecurity::connect_key_management`] una vez arrancado; hasta
/// entonces (y en modo degradado) falla cerrado y los SETs quedan pendientes.
pub struct AuditSecurity {
	pub adapters: AuditAdapters,
	set_signer: Arc<DeferredSetSigner>,
	intervals: BackgroundIntervals,
}

impl AuditSecurity {
	/// Como [`Adapters::from_config`]: con `IDP_DATABASE_URL` abre el pool,
	/// **aplica las migraciones** y, si falla, el arranque falla; sin ella
	/// usa memoria y lo avisa por stderr.
	pub async fn from_config(
		config: &AppConfig,
		audit_config: &AuditConfig,
		issuer: &str,
	) -> Result<Self, AuditStorageInitError> {
		let storage = match config.database_url_of(DatabaseContext::AuditAndSecurity) {
			Some(url) => {
				AuditAdapters::connect_postgres(
					url,
					audit_postgres::PoolSettings {
						max_size: config.context_databases.pool_size,
						..audit_postgres::PoolSettings::default()
					},
				)
				.await?
			}
			None => {
				tracing::warn!(
					"audit-and-security con almacenamiento volátil: solo \
					 desarrollo (sin IDP_DATABASE_URL la copia central, las alertas y la \
					 auditoría se pierden al reiniciar)"
				);
				AuditAdapters::in_memory()
			}
		};
		Ok(Self::with_storage(storage, config, audit_config, issuer))
	}

	/// Memoria (pruebas y desarrollo); no mira `IDP_DATABASE_URL`.
	pub fn in_memory(config: &AppConfig, audit_config: &AuditConfig, issuer: &str) -> Self {
		Self::with_storage(AuditAdapters::in_memory(), config, audit_config, issuer)
	}

	/// Configura el almacenamiento con el token de administración, el
	/// webhook, los clientes SSF, los metadatos del transmisor (`issuer` de
	/// `IDP_ISSUER`, `jwks_uri` = `<issuer>/jwks.json`) y la firma diferida.
	/// El orden importa: todo esto va **antes** de construir el suscriptor.
	fn with_storage(
		storage: AuditAdapters,
		config: &AppConfig,
		audit_config: &AuditConfig,
		issuer: &str,
	) -> Self {
		let set_signer = Arc::new(DeferredSetSigner::new());
		let jwks_uri = format!("{}/jwks.json", issuer.trim_end_matches('/'));
		let mut adapters = storage
			.with_admin_token(config.admin_token.as_deref())
			.with_set_signer(set_signer.clone())
			.with_transmitter(TransmitterMetadata::from_issuer(issuer, jwks_uri))
			.with_ssf_clients(audit_config.ssf_clients.clone());
		if let Some(webhook) = audit_config.webhook.clone() {
			adapters = adapters.with_webhook(webhook);
		}
		Self {
			adapters,
			set_signer,
			intervals: audit_config.intervals,
		}
	}

	/// Registra el suscriptor de la copia central de `key-management` en su
	/// registro del outbox, por cada tipo aprobado (decisión 9:
	/// `key-management` no importa este contexto).
	pub fn register_subscribers(&self, registry: SubscriberRegistry) -> SubscriberRegistry {
		self.register_subscribers_of(OriginContext::KeyManagement, registry)
	}

	/// Igual para el origen indicado (`identity-and-accounts` usa su propio
	/// registro de suscriptores). Suscribe los tipos documentados del origen
	/// más los de sus reglas de detección y de señales.
	pub fn register_subscribers_of(
		&self,
		origin: OriginContext,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		let subscriber = self.adapters.central_copy_subscriber(origin);
		subscriber
			.approved_types()
			.sorted()
			.into_iter()
			.fold(registry, |registry, event_type| {
				registry.subscribe(event_type, subscriber.clone())
			})
	}

	/// Los de `client-registry` (FR-102, FR-103 de ese contexto): la copia
	/// central y los efectos del ciclo de vida del cliente en su stream.
	pub fn register_client_registry_subscribers(
		&self,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		let lifecycle = self
			.adapters
			.client_lifecycle_subscriber(ClientLifecycleTypes::documented());
		lifecycle.approved_types().sorted().into_iter().fold(
			self.register_subscribers_of(OriginContext::ClientRegistry, registry),
			|registry, event_type| registry.subscribe(event_type, lifecycle.clone()),
		)
	}

	/// Conecta la firma RS256 de SETs al caso de uso de `key-management`
	/// (FR-049). En modo degradado la firma sigue fallando cerrado.
	pub fn connect_key_management(&self, key_management: &KeyManagement) {
		self.set_signer
			.connect(Arc::new(KeyManagementSetSigner::new(
				key_management.signer.clone(),
			)));
	}

	/// Arranca las tareas periódicas cuyas dependencias están configuradas.
	/// Hay que llamar a [`AuditBackground::shutdown`] al apagar.
	pub fn spawn_background(&self) -> AuditBackground {
		self.adapters.spawn_background(self.intervals)
	}
}

/// `identity-and-accounts` listo para cablear (T-05): adaptadores
/// (PostgreSQL con `IDP_DATABASE_URL`, esquema `idp_identity_and_accounts`, o
/// memoria), su propio relay del *outbox* hacia la copia central de
/// `audit-and-security` y el intervalo de la limpieza periódica.
pub struct IdentityAccounts {
	pub adapters: IdentityAdapters,
	subscribers: SubscriberRegistry,
	relay: Arc<OutboxRelay>,
	housekeeping_interval: Duration,
}

impl IdentityAccounts {
	/// Con `IDP_DATABASE_URL` abre el pool, **aplica las migraciones** y, si
	/// falla, el arranque falla; sin ella usa memoria y lo avisa. Lee
	/// `IDP_ADMIN_TOKEN` (de `config`), `IDP_ACCOUNTS_TOTP_KEY`,
	/// `IDP_PASSWORD_ARGON2_*`, `IDP_ACCOUNTS_HOUSEKEEPING_INTERVAL_SECS` e
	/// `IDP_SMTP_*` con
	/// `lookup`; una variable presente pero inválida impide arrancar y el
	/// error nombra la variable, nunca su valor.
	pub async fn from_config(
		config: &AppConfig,
		audit: &AuditSecurity,
		lookup: impl Fn(&str) -> Option<String> + Copy,
	) -> Result<Self, IdentityInitError> {
		let storage = match config.database_url_of(DatabaseContext::IdentityAndAccounts) {
			Some(url) => IdentityAdapters::connect_postgres(
				url,
				identity_postgres::PoolSettings {
					max_size: config.context_databases.pool_size,
					..identity_postgres::PoolSettings::default()
				},
			)
			.await
			.map_err(IdentityInitError::Storage)?,
			None => {
				tracing::warn!(
					"identity-and-accounts con almacenamiento volátil: solo \
					 desarrollo (sin IDP_DATABASE_URL las cuentas y su auditoría se pierden al \
					 reiniciar)"
				);
				IdentityAdapters::in_memory()
			}
		};
		Self::with_storage(storage, config, audit, lookup)
	}

	/// Memoria (pruebas y desarrollo); no mira `IDP_DATABASE_URL`.
	pub fn in_memory(
		config: &AppConfig,
		audit: &AuditSecurity,
		lookup: impl Fn(&str) -> Option<String> + Copy,
	) -> Result<Self, IdentityInitError> {
		Self::with_storage(IdentityAdapters::in_memory(), config, audit, lookup)
	}

	fn with_storage(
		storage: IdentityAdapters,
		config: &AppConfig,
		audit: &AuditSecurity,
		lookup: impl Fn(&str) -> Option<String> + Copy,
	) -> Result<Self, IdentityInitError> {
		let argon2 = Argon2Settings::from_lookup(lookup).map_err(IdentityInitError::Argon2)?;
		let mut adapters = storage
			.with_admin_token(config.admin_token.as_deref())
			.with_password_hasher(Arc::new(Argon2idPasswordHasher::new(argon2)))
			.with_totp_key_from_lookup(lookup)
			.map_err(IdentityInitError::TotpKey)?
			.with_legal_documents(
				legal_documents_from_lookup(lookup).map_err(IdentityInitError::LegalUrl)?,
			);
		if let Some(mailer) = SmtpMailer::from_lookup(lookup).map_err(IdentityInitError::Smtp)? {
			adapters = adapters.with_email_sender(Arc::new(IdentitySmtpEmailSender::new(mailer)));
		}
		let housekeeping_interval =
			housekeeping_interval_from_lookup(lookup).map_err(IdentityInitError::Housekeeping)?;
		// La copia central se suscribe al outbox del contexto; el relay es
		// propio (cada contexto tiene su outbox y su relay).
		let subscribers = audit.register_subscribers_of(
			OriginContext::IdentityAndAccounts,
			SubscriberRegistry::new(),
		);
		let relay = Self::relay_over(&adapters, &subscribers);
		Ok(Self {
			adapters,
			subscribers,
			relay,
			housekeeping_interval,
		})
	}

	fn relay_over(
		adapters: &IdentityAdapters,
		subscribers: &SubscriberRegistry,
	) -> Arc<OutboxRelay> {
		let clock = adapters.clock.clone();
		Arc::new(OutboxRelay::new(
			adapters.outbox.clone(),
			subscribers.clone(),
			Arc::new(move || clock.now()),
		))
	}

	/// Las contraseñas que elige la persona se consultan en la misma API que usa
	/// `authentication` (FR-082). Hay que llamarlo antes de construir el router.
	pub fn connect_leaked_passwords(&mut self, authentication: &Authentication) {
		self.adapters.chosen_passwords = Arc::new(ProbedLeakedPasswords::new(
			authentication.adapters.leaked_password_probe.clone(),
			self.adapters.leaked_passwords.clone(),
		));
	}

	/// Avisa cada baja de cuenta a los demás contextos (FR-049). Hay que
	/// llamarlo después de [`Authorization::connect_authentication`] y antes
	/// de pedir o arrancar el relay.
	///
	/// `authorization` va **antes** que `authentication`: así, si confirma a la
	/// primera, revoca los tokens por la baja, con el estado de la cuenta, y no
	/// por el cierre de cada sesión, que no lo lleva (FR-140 de
	/// `authorization`). Si falla, el cierre de sesiones no la espera.
	///
	/// Con `authorization` deshabilitado, `consent-and-grants` tampoco existe y
	/// no recibe el aviso: sus concesiones guardadas se conservan.
	pub fn connect_account_notices(
		&mut self,
		authentication: &Authentication,
		authorization: Option<&Authorization>,
	) {
		let mut registry = self.subscribers.clone();
		if let Some(authorization) = authorization {
			registry = AccountNoticeSubscriber::register(
				"identity-and-accounts.authorization-notices",
				Arc::new(AuthorizationAccountNotices::new(
					authorization.revocation_notices(),
				)),
				registry,
			);
		}
		registry = AccountNoticeSubscriber::register(
			"identity-and-accounts.authentication-notices",
			Arc::new(AuthenticationAccountNotices::new(
				authentication.adapters.login_flow(),
			)),
			registry,
		);
		if let Some(authorization) = authorization {
			registry = AccountNoticeSubscriber::register(
				"identity-and-accounts.consent-notices",
				Arc::new(ConsentAccountNotices::new(
					authorization.consent().lifecycle_notices(),
				)),
				registry,
			);
		}
		registry = PasswordChangeSubscriber::register(
			Arc::new(AuthenticationAccountNotices::new(
				authentication.adapters.login_flow(),
			)),
			registry,
		);
		self.relay = Self::relay_over(&self.adapters, &registry);
		self.subscribers = registry;
	}

	/// El relay del *outbox* del contexto (pruebas y sondeo manual).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		self.relay.clone()
	}

	/// Arranca el relay del *outbox* (una tarea por instancia). Hay que
	/// llamar a [`RelayHandle::shutdown`] al apagar.
	pub fn spawn_outbox_relay(&self, interval: Duration) -> RelayHandle {
		spawn_relay(self.relay.clone(), interval)
	}

	/// Arranca la limpieza periódica de lo vencido. Hay que llamar a
	/// [`IdentityBackground::shutdown`] al apagar.
	pub fn spawn_background(&self) -> IdentityBackground {
		spawn_housekeeping(
			Arc::new(self.adapters.purge_expired()),
			Arc::new(self.adapters.erase_due_accounts()),
			self.housekeeping_interval,
		)
	}
}

/// Fallo al preparar `identity-and-accounts`; nunca cita valores de
/// variables.
#[derive(Debug, Error)]
pub enum IdentityInitError {
	#[error("no se pudo preparar el almacenamiento de identity-and-accounts: {0}")]
	Storage(#[source] IdentityStorageInitError),
	#[error("IDP_PASSWORD_ARGON2_* inválida: {0}")]
	Argon2(#[source] Argon2SettingsError),
	#[error("IDP_ACCOUNTS_TOTP_KEY inválida: {0}")]
	TotpKey(#[source] TotpKeyError),
	#[error("{0}")]
	Housekeeping(#[source] HousekeepingConfigError),
	#[error("{0}")]
	Smtp(#[source] SmtpConfigError),
	#[error("{0}")]
	LegalUrl(#[source] InvalidLegalUrl),
}

/// `authentication` listo para cablear (T-07b): adaptadores (PostgreSQL con
/// `IDP_DATABASE_URL`, esquema `idp_authentication`, o memoria), las ACL hacia
/// `identity-and-accounts`, su relay del *outbox* hacia la copia central y el
/// mantenimiento periódico de sesiones.
///
/// Los adaptadores se pueden sustituir antes de construir el router o de
/// arrancar las tareas (las pruebas inyectan reloj y correo).
pub struct Authentication {
	pub adapters: AuthenticationAdapters,
	/// Contrato **provisional** con `authorization`, en memoria: solo cuenta
	/// mientras ese contexto está deshabilitado (entonces nadie crea
	/// solicitudes pendientes y los avisos de sesiones terminadas no salen del
	/// proceso). [`Authorization::connect_authentication`] lo sustituye.
	pub authorization: InMemoryAuthorization,
	allowed_origin: AllowedOrigin,
	relay: Arc<OutboxRelay>,
	maintenance_interval: Duration,
}

impl Authentication {
	/// Con `IDP_DATABASE_URL` abre el pool, **aplica las migraciones** y, si
	/// falla, el arranque falla; sin ella usa memoria y lo avisa. Lee
	/// `IDP_AUTHN_*` e `IDP_SMTP_*` con `lookup`; una variable presente pero inválida impide
	/// arrancar y el error nombra la variable, nunca su valor. `issuer`
	/// (`IDP_ISSUER`) es el único origen que puede cambiar estado (NFR-011).
	pub async fn from_config(
		config: &AppConfig,
		audit: &AuditSecurity,
		identity: &IdentityAccounts,
		issuer: &str,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Self, AuthnInitError> {
		let storage = match config.database_url_of(DatabaseContext::Authentication) {
			Some(url) => AuthenticationAdapters::connect_postgres(
				url,
				authn_postgres::PoolSettings {
					max_size: config.context_databases.pool_size,
					..authn_postgres::PoolSettings::default()
				},
			)
			.await
			.map_err(AuthnInitError::Storage)?,
			None => {
				tracing::warn!(
					"authentication con almacenamiento volátil: solo \
					 desarrollo (sin IDP_DATABASE_URL las sesiones y su auditoría se pierden al \
					 reiniciar)"
				);
				AuthenticationAdapters::in_memory()
			}
		};
		Self::with_storage(storage, config, audit, identity, issuer, lookup)
	}

	/// Memoria (pruebas y desarrollo); no mira `IDP_DATABASE_URL`.
	pub fn in_memory(
		config: &AppConfig,
		audit: &AuditSecurity,
		identity: &IdentityAccounts,
		issuer: &str,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Self, AuthnInitError> {
		Self::with_storage(
			AuthenticationAdapters::in_memory(),
			config,
			audit,
			identity,
			issuer,
			lookup,
		)
	}

	fn with_storage(
		storage: AuthenticationAdapters,
		config: &AppConfig,
		audit: &AuditSecurity,
		identity: &IdentityAccounts,
		issuer: &str,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Self, AuthnInitError> {
		let settings = AuthnConfig::from_lookup(&lookup).map_err(AuthnInitError::Config)?;
		let mailer = SmtpMailer::from_lookup(&lookup).map_err(AuthnInitError::Smtp)?;
		let allowed_origin = AllowedOrigin::from_issuer(issuer).map_err(AuthnInitError::Origin)?;
		let authorization = InMemoryAuthorization::new(storage.clock.clone());
		let source = &identity.adapters;
		let mut adapters = storage
			.with_admin_token(config.admin_token.as_deref())
			.with_authorization(
				Arc::new(authorization.clone()),
				Arc::new(authorization.clone()),
			)
			.with_identity(IdentityAccountsAcl::new(
				source.verify_credentials(),
				source.list_second_factors(),
				source.account_query.clone(),
			))
			.with_identity_factors(IdentitySecondFactorsAcl::new(IdentityFactorUseCases {
				list: source.list_second_factors(),
				verify_totp: source.verify_totp(),
				use_backup_code: source.use_backup_code(),
				enroll_totp: source.enroll_totp(),
				confirm_totp: source.confirm_totp(),
				store_email: source.store_email_factor(),
				generate_backup_codes: source.generate_backup_codes(),
			}))
			.with_identity_recovery(IdentityRecoveryAcl::new(
				source.find_account_by_email(),
				source.set_password(),
			));
		if let Some(probe) = settings.leaked_password_probe {
			adapters = adapters.with_leaked_password_probe(Arc::new(probe));
		}
		if let Some(mailer) = mailer {
			adapters = adapters.with_email_sender(Arc::new(AuthnSmtpEmailSender::new(mailer)));
		}
		let subscribers =
			audit.register_subscribers_of(OriginContext::Authentication, SubscriberRegistry::new());
		let clock: Arc<dyn AuthnClock> = adapters.clock.clone();
		let relay = Arc::new(OutboxRelay::new(
			adapters.outbox.clone(),
			subscribers,
			Arc::new(move || clock.now()),
		));
		Ok(Self {
			adapters,
			authorization,
			allowed_origin,
			relay,
			maintenance_interval: settings.maintenance_interval,
		})
	}

	/// Estado del router HTTP, con la recuperación y la consulta de auditoría.
	fn http_state(&self, max_body_bytes: usize) -> AuthnHttpState {
		AuthnHttpState::new(
			self.adapters.login_flow(),
			self.adapters.second_factor_flow(),
			self.allowed_origin.clone(),
		)
		.with_recovery(self.adapters.recovery_flow())
		.with_audit_query(self.adapters.query_audit_events())
		.with_max_body_bytes(max_body_bytes)
	}

	/// El relay del *outbox* del contexto (pruebas y sondeo manual).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		self.relay.clone()
	}

	/// Arranca el relay del *outbox*. Hay que llamar a
	/// [`RelayHandle::shutdown`] al apagar.
	pub fn spawn_outbox_relay(&self, interval: Duration) -> RelayHandle {
		spawn_relay(self.relay.clone(), interval)
	}

	/// Los correos que salen después de responder. Hay que esperarlos al
	/// apagar: su código ya está guardado.
	pub fn email_deliveries(&self) -> EmailDeliveries {
		self.adapters.email_deliveries.clone()
	}

	/// Arranca el mantenimiento periódico de sesiones (FR-053). Hay que llamar
	/// a [`AuthnBackground::shutdown`] al apagar.
	pub fn spawn_background(&self) -> AuthnBackground {
		spawn_session_maintenance(self.adapters.login_flow(), self.maintenance_interval)
	}
}

/// Fallo al preparar `authentication`; nunca cita valores de variables.
#[derive(Debug, Error)]
pub enum AuthnInitError {
	#[error("no se pudo preparar el almacenamiento de authentication: {0}")]
	Storage(#[source] AuthnStorageInitError),
	#[error("configuración de authentication inválida: {0}")]
	Config(#[source] AuthnConfigError),
	#[error("IDP_ISSUER no sirve como origen de authentication: {0}")]
	Origin(#[source] InvalidOrigin),
	#[error("{0}")]
	Smtp(#[source] SmtpConfigError),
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
	administration: KeyAdministration,
	scheduler: Arc<RotationScheduler>,
	outbox: Arc<dyn OutboxStore>,
	relay: Arc<OutboxRelay>,
}

/// Los casos de uso de la API de administración de claves y lo que hace falta
/// para rehacerlos cuando cambia quién autentica al administrador.
struct KeyAdministration {
	unit_of_work: Arc<dyn KeyUnitOfWork>,
	queries: Arc<dyn KeyQueries>,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
	clock: Arc<dyn KeyClock>,
	authenticator: Arc<dyn KeyAdminAuthenticator>,
}

impl KeyAdministration {
	fn admin_queries(&self) -> AdminKeyQueries {
		AdminKeyQueries::new(self.authenticator.clone(), self.queries.clone())
	}

	fn rotate(&self) -> RotateAlgorithm {
		RotateAlgorithm::new(
			self.authenticator.clone(),
			self.unit_of_work.clone(),
			self.queries.clone(),
			self.generator.clone(),
			self.custody.clone(),
			self.clock.clone(),
		)
	}

	fn revoke(&self) -> RevokeKey {
		RevokeKey::new(
			self.authenticator.clone(),
			self.unit_of_work.clone(),
			self.queries.clone(),
			self.generator.clone(),
			self.custody.clone(),
			self.clock.clone(),
		)
	}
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
			administration: KeyAdministration {
				unit_of_work: unit_of_work.clone(),
				queries: queries.clone(),
				generator: generator.clone(),
				custody: custody.clone(),
				clock: clock.clone(),
				authenticator: admin_authenticator,
			},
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

	/// Quién autentica al administrador de la API de claves. Hay que llamarlo
	/// antes de construir el router.
	pub fn connect_administration(&mut self, authenticator: Arc<dyn KeyAdminAuthenticator>) {
		self.administration.authenticator = authenticator;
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

	/// El JWKS publicado, para verificar lo firmado por el emisor.
	pub fn published_jwks(&self) -> Arc<PublishedJwks> {
		self.jwks.clone()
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
		let required = contributors
			.iter()
			.map(|contributor| contributor.context())
			.filter(|context| *context == DiscoveryContext::Authorization)
			.fold(RequiredContexts::mvp(), RequiredContexts::requiring);
		KeyHttpState {
			jwks: self.jwks.clone(),
			discovery: Arc::new(DiscoveryComposer::new(
				issuer,
				AlgorithmCatalog::mvp(),
				contributors,
				required,
			)),
			admin_queries: Arc::new(self.administration.admin_queries()),
			rotate: Arc::new(self.administration.rotate()),
			revoke: Arc::new(self.administration.revoke()),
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
	build_router(registry_state(config, adapters))
}

fn registry_state(config: &AppConfig, adapters: Adapters) -> AppState {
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
		..
	} = adapters;
	// La política de algoritmos sale del catálogo de key-management (FR-030).
	let registry = Arc::new(
		RegistryConfig::new(config.registration_endpoint.clone())
			.with_algorithm_catalog(algorithm_catalog.as_ref()),
	);

	AppState {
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
		list_audit_events: Arc::new(ListAuditEvents::new(auth.clone(), queries)),
		admin_authenticator: auth,
		max_body_bytes: config.max_body_bytes,
	}
}

/// Router completo: `client-registry` más `key-management` (publicación:
/// `/jwks.json`, `/.well-known/openid-configuration`,
/// `/.well-known/ssf-configuration`; y la API de administración
/// `/admin/keys…`, `/admin/key-events`). Aquí solo `client-registry` aporta
/// campos al descubrimiento (`registration_endpoint`): los demás contextos no
/// cuentan como requeridos (decisión 18), así que el documento OpenID sale con
/// los campos de `client-registry` y el de SSF, sin contributor que aporte
/// campos, responde 404 (decisión 23). `authorization` se compone con
/// [`build_app_with_authorization`].
pub fn build_app_with_keys(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
) -> Router {
	key_router(config, key_management, issuer, Vec::new()).merge(build_app_with(config, adapters))
}

/// Router completo con `audit-and-security`: lo de
/// [`build_app_with_keys`] más su API (`/admin/security-events`,
/// `/admin/alerts`, `/admin/ip-blocks…`, `/admin/streams/…`, las rutas
/// `/ssf/…` y la consulta de su auditoría en
/// [`AUDIT_SECURITY_EVENTS_PATH`]) y su aporte (`issuer`, `jwks_uri` y los
/// endpoints) a `/.well-known/ssf-configuration`.
///
/// Aplica `reject_blocked_ip` a `POST /register` (FR-104 de
/// `client-registry`); [`build_app_with_identity`] lo aplica al alta abierta
/// de cuentas.
pub fn build_app_with_audit(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
	audit: &AuditSecurity,
) -> Router {
	build_app_with_audit_and(config, adapters, key_management, issuer, audit, Vec::new())
}

fn build_app_with_audit_and(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
	audit: &AuditSecurity,
	mut contributors: Vec<Arc<dyn DiscoveryContributor>>,
) -> Router {
	contributors.extend(
		audit
			.adapters
			.discovery_contributor()
			.map(|contributor| Arc::new(contributor) as Arc<dyn DiscoveryContributor>),
	);
	let audit_router =
		audit_http::build_router_at(audit.adapters.http_state(), AUDIT_SECURITY_EVENTS_PATH);
	// FR-104 de `client-registry`: solo `POST /register` rechaza una IP
	// bloqueada (`route_layer`: otro método sigue siendo un 405).
	let block_query = audit.adapters.ip_block_query();
	let registry_router =
		build_registry_router_guarding_register(registry_state(config, adapters), |route| {
			route.route_layer(axum::middleware::from_fn_with_state(
				block_query,
				audit_http::reject_blocked_ip,
			))
		});
	key_router(config, key_management, issuer, contributors)
		.merge(registry_router)
		.merge(audit_router)
}

/// Router completo con `identity-and-accounts` (T-05): lo de
/// [`build_app_with_audit`] más `POST /accounts/register`,
/// `POST /accounts/verify-email`, `POST /accounts/resend-code` y
/// `GET /admin/accounts/audit-events`. El alta abierta pasa por
/// `reject_blocked_ip` (FR-028): una IP bloqueada recibe 429 sin procesar la
/// petición.
pub fn build_app_with_identity(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
	audit: &AuditSecurity,
	identity: &IdentityAccounts,
) -> Router {
	build_app_with_audit(config, adapters, key_management, issuer, audit)
		.merge(identity_router(audit, identity))
}

fn identity_router(audit: &AuditSecurity, identity: &IdentityAccounts) -> Router {
	let block_query = audit.adapters.ip_block_query();
	build_router_guarding_register(identity.adapters.http_state(), |route| {
		route.layer(axum::middleware::from_fn_with_state(
			block_query,
			audit_http::reject_blocked_ip,
		))
	})
}

/// Router completo con `authentication` (T-07b): lo de
/// [`build_app_with_identity`] más las rutas `/authn/…` y
/// `GET /admin/authn/audit-events`. Los endpoints de inicio de sesión
/// (contraseña, segundo factor, inscripción de factor y recuperación) pasan por
/// `reject_blocked_ip` (FR-107, FR-108): 429 sin procesar la petición, y falla
/// abierto si la consulta no responde.
pub fn build_app_with_authentication(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
	audit: &AuditSecurity,
	identity: &IdentityAccounts,
	authentication: &Authentication,
) -> Router {
	build_app_with_identity(config, adapters, key_management, issuer, audit, identity)
		.merge(authentication_router(config, audit, authentication))
}

fn authentication_router(
	config: &AppConfig,
	audit: &AuditSecurity,
	authentication: &Authentication,
) -> Router {
	let block_query = audit.adapters.ip_block_query();
	build_router_guarding_sign_in(authentication.http_state(config.max_body_bytes), |route| {
		route.layer(axum::middleware::from_fn_with_state(
			block_query.clone(),
			audit_http::reject_blocked_ip,
		))
	})
}

/// Router completo con `authorization`: lo de
/// [`build_app_with_authentication`] más sus rutas, las de
/// `consent-and-grants` (se habilitan juntos) y sus campos del
/// descubrimiento (FR-108). Con `None` (contexto deshabilitado) es
/// exactamente [`build_app_with_authentication`].
///
/// Antes hay que llamar a [`Authorization::connect_authentication`], a
/// [`Authorization::connect_audit`] y a
/// [`Authorization::connect_administration`]: sin la última, la
/// administración seguiría con el token estático.
#[allow(clippy::too_many_arguments)]
pub fn build_app_with_authorization(
	config: &AppConfig,
	adapters: Adapters,
	key_management: &KeyManagement,
	issuer: &str,
	audit: &AuditSecurity,
	identity: &IdentityAccounts,
	authentication: &Authentication,
	authorization: Option<&Authorization>,
) -> Router {
	let Some(authorization) = authorization else {
		return build_app_with_authentication(
			config,
			adapters,
			key_management,
			issuer,
			audit,
			identity,
			authentication,
		);
	};
	let contributor: Arc<dyn DiscoveryContributor> =
		Arc::new(AuthorizationDiscoveryContributor::new(issuer));
	build_app_with_audit_and(
		config,
		adapters,
		key_management,
		issuer,
		audit,
		vec![contributor],
	)
	.merge(identity_router(audit, identity))
	.merge(authentication_router(config, audit, authentication))
	.merge(authorization.router(key_management, identity, authentication, issuer, audit))
}

/// Rutas de `key-management`. `client-registry` siempre aporta sus campos al
/// descubrimiento.
fn key_router(
	config: &AppConfig,
	key_management: &KeyManagement,
	issuer: &str,
	extra: Vec<Arc<dyn DiscoveryContributor>>,
) -> Router {
	let mut contributors: Vec<Arc<dyn DiscoveryContributor>> = vec![Arc::new(
		ClientRegistryDiscoveryContributor::new(config.registration_endpoint.clone()),
	)];
	contributors.extend(extra);
	key_http::build_router(key_management.http_state(issuer, contributors, config.max_body_bytes))
}

/// Fallo al arrancar o al servir.
#[derive(Debug, Error)]
pub enum ServeError {
	/// Falta una dependencia obligatoria fuera de desarrollo (OP-001).
	#[error("{0}")]
	Environment(#[source] EnvironmentError),
	/// No se pudo escuchar la señal de terminación.
	#[error("no se pudo escuchar la señal de terminación: {0}")]
	Signal(#[source] io::Error),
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
	/// No se pudo preparar el almacenamiento de `audit-and-security`.
	#[error("no se pudo preparar el almacenamiento de audit-and-security: {0}")]
	AuditStorage(#[source] AuditStorageInitError),
	/// Una variable de `audit-and-security` está presente pero no es válida.
	#[error("configuración de audit-and-security inválida: {0}")]
	AuditConfig(#[source] AuditConfigError),
	/// No se pudo preparar `identity-and-accounts` (almacenamiento o una
	/// variable inválida).
	#[error("{0}")]
	Identity(#[source] IdentityInitError),
	/// No se pudo preparar `authentication` (almacenamiento o una variable
	/// inválida).
	#[error("{0}")]
	Authentication(#[source] AuthnInitError),
	/// No se pudo preparar `authorization`.
	#[error("{0}")]
	Authorization(#[source] AuthorizationInitError),
}

/// Fallo al definir al primer administrador.
#[derive(Debug, Error)]
pub enum GrantFirstAdminError {
	/// Sin base no hay cuentas: la memoria de este proceso está vacía.
	#[error("hace falta IDP_DATABASE_URL: las cuentas están en la base")]
	NoDatabase,
	#[error("no se pudo preparar el almacenamiento de identity-and-accounts: {0}")]
	Storage(#[source] IdentityStorageInitError),
	#[error("{0}")]
	Refused(#[source] FirstAdministratorError),
}

/// Define al primer administrador (FR-065): lo ejecuta el operador de
/// despliegue, una vez, con la cuenta ya activa. Devuelve su `sub`. El evento
/// queda en el outbox y lo entrega el servicio en marcha.
pub async fn grant_first_admin(
	database_url: Option<&str>,
	email: &str,
) -> Result<String, GrantFirstAdminError> {
	let url = database_url.ok_or(GrantFirstAdminError::NoDatabase)?;
	let adapters =
		IdentityAdapters::connect_postgres(url, identity_postgres::PoolSettings::default())
			.await
			.map_err(GrantFirstAdminError::Storage)?;
	adapters
		.define_first_administrator()
		.execute(email)
		.await
		.map(|sub| sub.as_str().to_owned())
		.map_err(GrantFirstAdminError::Refused)
}

/// Envuelve la aplicación entera para que todos los contextos vean la IP del
/// cliente aunque la conexión venga de un proxy de confianza (FR-088, BR-029).
/// Debe ser la capa más externa.
pub fn behind_trusted_proxies(app: Router, proxies: TrustedProxies) -> Router {
	app.layer(axum::middleware::from_fn_with_state(
		Arc::new(proxies),
		audit_http::resolve_client_ip,
	))
}

/// Sirve la aplicación **solo con TLS** (NFR-004, D-22): rustls con el
/// proveedor criptográfico `ring`. Sin certificado válido no arranca y no
/// hay un puerto en claro. Los mensajes no incluyen secretos.
pub async fn serve(config: AppConfig) -> Result<(), ServeError> {
	let terminated = termination_signal().map_err(ServeError::Signal)?;
	check_environment(&config, |name| std::env::var(name).ok()).map_err(ServeError::Environment)?;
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
	let mut adapters = Adapters::from_config(&config)
		.await
		.map_err(ServeError::Storage)?;
	// `audit-and-security`: una variable presente pero inválida (webhook,
	// clientes SSF, intervalos) impide arrancar.
	let audit_config = AuditConfig::from_env().map_err(ServeError::AuditConfig)?;
	let mut audit = AuditSecurity::from_config(&config, &audit_config, &issuer)
		.await
		.map_err(ServeError::AuditStorage)?;
	// `authorization` conecta `audit-and-security` a sus tokens: antes de
	// registrar ningún suscriptor. Sin catálogo de resource servers queda
	// deshabilitado.
	let authorization = Authorization::from_config(&config, &adapters, &mut audit, |name| {
		std::env::var(name).ok()
	})
	.await
	.map_err(ServeError::Authorization)?;
	// La copia central y los efectos en el stream se suscriben al outbox de
	// `client-registry` (FR-102, FR-103).
	adapters.subscribers = audit.register_client_registry_subscribers(adapters.subscribers);
	// Los avisos del ciclo de vida del cliente a `consent-and-grants`
	// (FR-097, FR-098).
	if let Some(authorization) = &authorization {
		adapters.subscribers = authorization
			.consent()
			.register_client_registry_subscribers(adapters.subscribers);
	}
	// `key-management`: la clave maestra ausente o inválida no impide
	// arrancar (FR-033); un fallo de almacenamiento o de generación, sí.
	let mut key_adapters = KeyManagementAdapters::from_config(&config, &key_config)
		.await
		.map_err(ServeError::KeyStorage)?;
	// La copia central se suscribe al outbox de `key-management` antes de
	// que éste arranque (decisión 9).
	key_adapters.subscribers = audit.register_subscribers(key_adapters.subscribers);
	let mut key_management = KeyManagement::start(key_adapters)
		.await
		.map_err(ServeError::KeyBootstrap)?;
	audit.connect_key_management(&key_management);
	// `identity-and-accounts`: con su propio outbox y relay hacia la copia
	// central.
	let mut identity =
		IdentityAccounts::from_config(&config, &audit, |name| std::env::var(name).ok())
			.await
			.map_err(ServeError::Identity)?;
	// `authentication`: consume identidad por sus ACL y publica por su propio
	// outbox.
	let mut authentication =
		Authentication::from_config(&config, &audit, &identity, &issuer, |name| {
			std::env::var(name).ok()
		})
		.await
		.map_err(ServeError::Authentication)?;
	if std::env::var(SMTP_URL_VAR).map_or(true, |url| url.trim().is_empty()) {
		tracing::warn!(
			"sin {SMTP_URL_VAR} los correos no se envían: los códigos y avisos \
			 no llegan a nadie (solo desarrollo)"
		);
	}
	if authorization.is_some() && !audit_config.ssf_clients.is_empty() {
		tracing::warn!(
			"IDP_SSF_CLIENTS se ignora: con authorization habilitado los \
			 receptores se autentican por introspección"
		);
	}
	if authorization.is_some() && config.admin_token.is_some() {
		tracing::warn!(
			"IDP_ADMIN_TOKEN se ignora: con authorization habilitado la \
			 administración exige el access token de un administrador con mfa"
		);
	}
	if let Some(authorization) = &authorization {
		authorization.connect_authentication(&mut authentication);
		authorization.connect_audit(&mut audit, &key_management, &identity, &issuer);
		authorization.connect_administration(
			&mut adapters,
			&mut key_management,
			&mut audit,
			&mut identity,
			&mut authentication,
			&issuer,
		);
	}
	identity.connect_account_notices(&authentication, authorization.as_ref());
	identity.connect_leaked_passwords(&authentication);
	let registry_relay = adapters.outbox_relay();
	let health = health_router(adapters.storage_probe.clone());
	let app = build_app_with_authorization(
		&config,
		adapters,
		&key_management,
		&issuer,
		&audit,
		&identity,
		&authentication,
		authorization.as_ref(),
	)
	.merge(health);
	let app = behind_trusted_proxies(app, audit_config.trusted_proxies.clone());
	// La capa más externa: cubre también a las demás capas.
	let app = with_request_logs(app);
	// Programador de rotación (US-006, US-007): una tarea por instancia.
	let rotation = key_management.spawn_rotation_scheduler(POLL_INTERVAL);
	// Relay del outbox (ADR-004): una tarea por instancia.
	let relay = key_management.spawn_outbox_relay(OUTBOX_POLL_INTERVAL);
	let registry_relay = spawn_relay(registry_relay, OUTBOX_POLL_INTERVAL);
	let identity_relay = identity.spawn_outbox_relay(OUTBOX_POLL_INTERVAL);
	let identity_background = identity.spawn_background();
	tracing::info!(
		"identity-and-accounts: tareas periódicas: {}",
		identity_background.task_names().join(", ")
	);
	let authentication_relay = authentication.spawn_outbox_relay(OUTBOX_POLL_INTERVAL);
	let authentication_background = authentication.spawn_background();
	tracing::info!(
		"authentication: tareas periódicas: {}",
		authentication_background.task_names().join(", ")
	);
	// Tareas de `audit-and-security` (webhook, SETs, purga, bloqueos): solo
	// las que tienen su dependencia configurada.
	let audit_background = audit.spawn_background();
	tracing::info!(
		"audit-and-security: tareas periódicas: {}",
		audit_background.task_names().join(", ")
	);
	let authorization_tasks = authorization.as_ref().map(|authorization| {
		let consent = authorization.consent();
		(
			authorization.spawn_outbox_relay(OUTBOX_POLL_INTERVAL),
			authorization.spawn_background(),
			consent.spawn_outbox_relay(OUTBOX_POLL_INTERVAL),
			consent.spawn_background(),
		)
	});
	tracing::info!(
		"authorization y consent-and-grants: {}",
		if authorization.is_some() {
			"habilitados"
		} else {
			"deshabilitados, sin IDP_AUTHZ_RESOURCE_SERVERS"
		}
	);
	tracing::info!(
		"«Mi cuenta»: {}",
		if authorization
			.as_ref()
			.is_some_and(Authorization::has_account_pages)
		{
			"habilitada"
		} else {
			"deshabilitada, sin authorization o sin IDP_ACCOUNT_PAGES_CLIENT_ID"
		}
	);
	tracing::info!("key-management: {}", key_management.custody_summary());
	tracing::info!(
		"escuchando solo con TLS en {} (administración: {}; almacenamiento: {})",
		config.bind_addr,
		match (&authorization, &config.admin_token) {
			(Some(_), _) => "con el access token de un administrador con mfa",
			(None, Some(_)) => "con IDP_ADMIN_TOKEN, solo para la puesta en marcha",
			(None, None) => "deshabilitada, sin authorization ni IDP_ADMIN_TOKEN",
		},
		if config
			.database_url_of(DatabaseContext::ClientRegistry)
			.is_some()
		{
			"PostgreSQL"
		} else {
			"memoria volátil"
		}
	);
	let shared_role = DatabaseContext::ALL
		.iter()
		.filter(|context| config.context_databases.url_of(**context).is_none())
		.count();
	if config.database_url.is_some() && shared_role > 1 {
		tracing::warn!(
			"{shared_role} contextos comparten el rol SQL de \
			 IDP_DATABASE_URL; en producción cada uno usa el suyo (ADR-002)"
		);
	}
	let handle = Handle::new();
	drain_on(terminated, handle.clone(), DRAIN_TIMEOUT);
	let served = axum_server::bind_rustls(config.bind_addr, tls)
		.handle(handle)
		.serve(app.into_make_service_with_connect_info::<SocketAddr>())
		.await
		.map_err(ServeError::Serve);
	// Apagado ordenado: el sondeo en curso termina y cada tarea se detiene, con
	// un plazo total (OP-002): una tarea colgada no retiene el proceso.
	let email_deliveries = authentication.email_deliveries();
	let stop_tasks = async move {
		email_deliveries.finish().await;
		if let Some(rotation) = rotation {
			rotation.shutdown().await;
		}
		relay.shutdown().await;
		registry_relay.shutdown().await;
		identity_relay.shutdown().await;
		identity_background.shutdown().await;
		authentication_relay.shutdown().await;
		authentication_background.shutdown().await;
		audit_background.shutdown().await;
		if let Some((relay, background, consent_relay, consent_background)) = authorization_tasks {
			relay.shutdown().await;
			background.shutdown().await;
			consent_relay.shutdown().await;
			consent_background.shutdown().await;
		}
	};
	if tokio::time::timeout(TASKS_TIMEOUT, stop_tasks)
		.await
		.is_err()
	{
		tracing::warn!("una tarea periódica no terminó a tiempo; se cierra igual");
	}
	served
}
