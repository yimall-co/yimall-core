//! Pool de conexiones.

use std::time::Duration;

use postgres::NoTls;
use r2d2_postgres::PostgresConnectionManager;

use super::error::StorageInitError;

/// Pool de conexiones sin TLS (ver la pregunta abierta en el módulo).
pub type PgPool = r2d2::Pool<PostgresConnectionManager<NoTls>>;
pub(super) type PgConnection = r2d2::PooledConnection<PostgresConnectionManager<NoTls>>;

/// Parámetros del pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
	/// Conexiones máximas abiertas a la vez.
	pub max_size: u32,
	/// Cuánto espera una operación por una conexión libre, y cuánto espera
	/// `connect_pool` a que la base responda.
	pub connection_timeout: Duration,
}

impl Default for PoolSettings {
	fn default() -> Self {
		Self {
			max_size: 10,
			connection_timeout: Duration::from_secs(5),
		}
	}
}

/// Abre un pool con la configuración de conexión dada. Falla si no logra
/// abrir una conexión dentro de `connection_timeout`, para que el arranque
/// no continúe sin base de datos.
pub fn connect_pool(
	mut config: postgres::Config,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	config.connect_timeout(settings.connection_timeout);
	let manager = PostgresConnectionManager::new(config, NoTls);
	r2d2::Pool::builder()
		.max_size(settings.max_size.max(1))
		.min_idle(Some(1))
		.connection_timeout(settings.connection_timeout)
		.build(manager)
		.map_err(|error| StorageInitError::Connect(error.to_string()))
}

/// Como [`connect_pool`], desde una URL `postgres://…`. El error de una URL
/// inválida no la reproduce: puede llevar la contraseña.
pub fn connect_pool_from_url(
	url: &str,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	let config = url
		.parse::<postgres::Config>()
		.map_err(|_| StorageInitError::InvalidUrl)?;
	connect_pool(config, settings)
}
