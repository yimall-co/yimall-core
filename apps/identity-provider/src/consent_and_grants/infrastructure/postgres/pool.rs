//! PostgreSQL connection with SeaORM: pool, fixed schema and migrations.

use std::time::Duration;

use sea_orm::{
	ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement,
	TransactionTrait,
};
use sea_orm_migration::MigratorTrait;
use url::Url;

use super::error::{StorageInitError, init_detail};
use super::migration::Migrator;

/// Schema of the `consent-and-grants` context (ADR-002, `<app>_<context>`): its
/// tables and `seaql_migrations`; nothing in `public`.
pub const SCHEMA: &str = "idp_consent_and_grants";

/// Pool parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
	/// Connections open at once.
	pub max_size: u32,
	/// How long an operation waits for a free connection, and the first
	/// connection for the database to answer.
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

/// Pool whose connections have `search_path` set to the schema of the
/// context. Cloning shares it.
#[derive(Clone)]
pub struct PgPool {
	db: DatabaseConnection,
	schema: String,
}

impl PgPool {
	/// The underlying pool, for operations and tests.
	pub fn connection(&self) -> &DatabaseConnection {
		&self.db
	}

	/// Schema in the `search_path` of every connection.
	pub fn schema(&self) -> &str {
		&self.schema
	}

	pub(super) fn db(&self) -> &DatabaseConnection {
		&self.db
	}
}

/// A simple identifier with nothing to quote, never `public` (ADR-002).
fn valid_schema(schema: &str) -> bool {
	let mut chars = schema.chars();
	schema != "public"
		&& schema.len() <= 63
		&& chars
			.next()
			.is_some_and(|first| first.is_ascii_lowercase() || first == '_')
		&& chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Opens a pool on [`SCHEMA`], failing if no connection opens in time. An
/// invalid URL is not echoed: it can carry the password.
pub async fn connect_pool_from_url(
	url: &str,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	connect_pool_in_schema(url, SCHEMA, settings).await
}

/// Like [`connect_pool_from_url`] with another schema (tests isolate each
/// case in its own).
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

/// Applies the pending migrations in **one transaction** under an advisory
/// lock, so two starts do not collide and a failure leaves nothing half done.
/// The schema is created if missing; the SQL role is not created here.
pub async fn migrate(pool: &PgPool) -> Result<(), StorageInitError> {
	run_migrations(pool)
		.await
		.map_err(|error| StorageInitError::Migration(init_detail(&error)))
}

async fn run_migrations(pool: &PgPool) -> Result<(), sea_orm::DbErr> {
	// Hand-written SQL (ADR-005): migration start-up; SeaORM does not express
	// advisory locks, catalogue lookups or `CREATE SCHEMA`.
	let txn = pool.db.begin().await?;
	txn.execute_raw(Statement::from_sql_and_values(
		DbBackend::Postgres,
		"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
		[format!("migrations:{}", pool.schema).into()],
	))
	.await?;
	// Only if missing: `CREATE SCHEMA IF NOT EXISTS` needs CREATE on the
	// database even when the schema exists.
	let exists = txn
		.query_one_raw(Statement::from_sql_and_values(
			DbBackend::Postgres,
			"SELECT 1 FROM pg_namespace WHERE nspname = $1::text",
			[pool.schema.clone().into()],
		))
		.await?
		.is_some();
	if !exists {
		// The name was validated as a simple identifier (`valid_schema`).
		txn.execute_unprepared(&format!("CREATE SCHEMA \"{}\"", pool.schema))
			.await?;
	}
	Migrator::up(&txn, None).await?;
	txn.commit().await
}
