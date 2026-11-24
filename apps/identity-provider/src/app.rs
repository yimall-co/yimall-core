//! Composition root de la librería: cablea los adaptadores con los casos de
//! uso y el router, y sirve la aplicación solo con TLS.
//!
//! `main.rs` solo lee la configuración y llama a [`serve`]; toda la lógica de
//! cableado vive aquí para poder probarla sin abrir un socket.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use thiserror::Error;

use crate::client_registry::application::ports::{
	AdminAuthenticator, Clock, EventPublisher, JwksFetcher, SecretGenerator, SecretHasher,
	UnitOfWork,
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
use crate::client_registry::infrastructure::memory::InMemoryStore;
use crate::client_registry::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresClientQueries, PostgresUnitOfWork, StorageInitError,
	connect_pool_from_url, migrate,
};
use crate::client_registry::interface::http::{AppState, build_router};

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
	/// Es bloqueante: el cliente `postgres` síncrono no debe llamarse desde
	/// un hilo de ejecución asíncrona (usa `spawn_blocking`, como `serve`).
	pub fn from_config(config: &AppConfig) -> Result<Self, StorageInitError> {
		Self::from_config_with(config, PoolSettings::default())
	}

	/// Como [`Adapters::from_config`] con los parámetros del pool dados.
	pub fn from_config_with(
		config: &AppConfig,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		match config.database_url.as_deref() {
			Some(url) => {
				let pool = connect_pool_from_url(url, settings)?;
				migrate(&pool)?;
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
	let registry = Arc::new(RegistryConfig::new(config.registration_endpoint.clone()));
	let Adapters {
		unit_of_work: uow,
		queries,
		hasher,
		generator,
		clock,
		jwks_fetcher,
		publisher,
		admin_authenticator: auth,
	} = adapters;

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
	/// La tarea de arranque del almacenamiento se interrumpió.
	#[error("la preparación del almacenamiento se interrumpió")]
	StorageInterrupted,
}

/// Sirve la aplicación **solo con TLS** (NFR-004, D-22): rustls con el
/// proveedor criptográfico `ring`. Sin certificado válido no arranca y no
/// hay un puerto en claro. Los mensajes no incluyen secretos.
pub async fn serve(config: AppConfig) -> Result<(), ServeError> {
	let tls = RustlsConfig::from_pem_file(&config.tls_cert_path, &config.tls_key_path)
		.await
		.map_err(ServeError::Tls)?;
	// El cliente de PostgreSQL es síncrono: se prepara fuera del hilo
	// asíncrono. Si la base no responde o las migraciones fallan, no arranca.
	let storage_config = config.clone();
	let adapters = tokio::task::spawn_blocking(move || Adapters::from_config(&storage_config))
		.await
		.map_err(|_| ServeError::StorageInterrupted)?
		.map_err(ServeError::Storage)?;
	let app = build_app_with(&config, adapters);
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
	axum_server::bind_rustls(config.bind_addr, tls)
		.serve(app.into_make_service_with_connect_info::<SocketAddr>())
		.await
		.map_err(ServeError::Serve)
}
