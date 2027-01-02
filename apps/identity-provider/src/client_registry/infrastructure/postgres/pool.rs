//! Conexión a PostgreSQL con SeaORM: pool, esquema fijo y migraciones.

use std::time::Duration;

use sea_orm::{
	ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement,
	TransactionTrait,
};
use sea_orm_migration::MigratorTrait;
use url::Url;

use super::error::{StorageInitError, init_detail};
use super::migration::Migrator;

/// Esquema propio del contexto `client-registry` (ADR-002,
/// `<app>_<contexto>`). Las tablas y `seaql_migrations` viven aquí; nada
/// en `public`.
pub const SCHEMA: &str = "idp_client_registry";

/// Parámetros del pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
	/// Conexiones máximas abiertas a la vez.
	pub max_size: u32,
	/// Cuánto espera una operación por una conexión libre, y cuánto espera
	/// la conexión inicial a que la base responda.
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

/// Pool de conexiones SeaORM con el `search_path` fijado al esquema del
/// contexto. Se clona barato (comparte el pool).
#[derive(Clone)]
pub struct PgPool {
	db: DatabaseConnection,
	schema: String,
}

impl PgPool {
	/// Conexión (pool) subyacente, para SQL de operación y pruebas.
	pub fn connection(&self) -> &DatabaseConnection {
		&self.db
	}

	/// Esquema fijado en el `search_path` de cada conexión.
	pub fn schema(&self) -> &str {
		&self.schema
	}

	/// Si la base contesta (OP-004 de la especificación general).
	pub async fn ping(&self) -> bool {
		self.db.ping().await.is_ok()
	}

	pub(super) fn db(&self) -> &DatabaseConnection {
		&self.db
	}
}

/// Un identificador simple (minúsculas, dígitos y `_`), sin comillas que
/// escapar, y nunca `public` (ADR-002).
fn valid_schema(schema: &str) -> bool {
	let mut chars = schema.chars();
	schema != "public"
		&& schema.len() <= 63
		&& chars
			.next()
			.is_some_and(|first| first.is_ascii_lowercase() || first == '_')
		&& chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Abre un pool sobre el esquema [`SCHEMA`]. Falla si no logra abrir una
/// conexión dentro de `connection_timeout`, para que el arranque no
/// continúe sin base de datos. El error de una URL inválida no la
/// reproduce: puede llevar la contraseña.
pub async fn connect_pool_from_url(
	url: &str,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	connect_pool_in_schema(url, SCHEMA, settings).await
}

/// Como [`connect_pool_from_url`] con otro esquema (las pruebas aíslan cada
/// caso en el suyo).
pub async fn connect_pool_in_schema(
	url: &str,
	schema: &str,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	if !valid_schema(schema) {
		return Err(StorageInitError::InvalidSchema);
	}
	Url::parse(url).map_err(|_| StorageInitError::InvalidUrl)?;
	let mut options = ConnectOptions::new(url.to_owned());
	options
		.max_connections(settings.max_size.max(1))
		.min_connections(1)
		.connect_timeout(settings.connection_timeout)
		.acquire_timeout(settings.connection_timeout)
		.sqlx_logging(false)
		.set_schema_search_path(schema);
	let db = Database::connect(options)
		.await
		.map_err(|error| StorageInitError::Connect(init_detail(&error)))?;
	Ok(PgPool {
		db,
		schema: schema.to_owned(),
	})
}

/// Aplica las migraciones pendientes en el esquema del pool.
///
/// Todo ocurre en **una transacción** con un candado consultivo, así dos
/// arranques simultáneos no se pisan y un fallo no deja migraciones a medias.
/// Antes de instalar `seaql_migrations` (que vive en el esquema) el esquema
/// debe existir: se crea aquí si falta. El rol SQL y sus privilegios son de
/// operación y no se crean.
pub async fn migrate(pool: &PgPool) -> Result<(), StorageInitError> {
	run_migrations(pool)
		.await
		.map_err(|error| StorageInitError::Migration(init_detail(&error)))
}

async fn run_migrations(pool: &PgPool) -> Result<(), sea_orm::DbErr> {
	// SQL a mano (ADR-005): SeaORM no expresa candados consultivos ni
	// `CREATE SCHEMA`. La consulta a `pg_namespace` lee el catálogo del
	// sistema (no una tabla del contexto, sin entidad) como parte del
	// arranque de las migraciones.
	let txn = pool.db.begin().await?;
	txn.execute_raw(Statement::from_sql_and_values(
		DbBackend::Postgres,
		"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
		[format!("migrations:{}", pool.schema).into()],
	))
	.await?;
	// Solo se intenta crear si falta: `CREATE SCHEMA IF NOT EXISTS` exige el
	// privilegio CREATE sobre la base incluso cuando el esquema ya existe.
	let exists = txn
		.query_one_raw(Statement::from_sql_and_values(
			DbBackend::Postgres,
			"SELECT 1 FROM pg_namespace WHERE nspname = $1::text",
			[pool.schema.clone().into()],
		))
		.await?
		.is_some();
	if !exists {
		// El nombre se validó como identificador simple (`valid_schema`).
		txn.execute_unprepared(&format!("CREATE SCHEMA \"{}\"", pool.schema))
			.await?;
	}
	Migrator::up(&txn, None).await?;
	txn.commit().await
}
