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

/// Own schema of the `authentication` context (ADR-002,
/// `<app>_<context>`). The tables and `seaql_migrations` live here; nothing in
/// `public`.
pub const SCHEMA: &str = "idp_authentication";

/// Pool parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
	/// Maximum connections open at once.
	pub max_size: u32,
	/// How long an operation waits for a free connection, and how long the
	/// initial connection waits for the database to answer.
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

/// SeaORM connection pool with the `search_path` fixed to the context schema.
/// Cloning is cheap (it shares the pool).
#[derive(Clone)]
pub struct PgPool {
	db: DatabaseConnection,
	schema: String,
}

impl PgPool {
	/// Underlying connection (pool), for operation SQL and tests.
	pub fn connection(&self) -> &DatabaseConnection {
		&self.db
	}

	/// Schema fixed in the `search_path` of every connection.
	pub fn schema(&self) -> &str {
		&self.schema
	}

	pub(super) fn db(&self) -> &DatabaseConnection {
		&self.db
	}
}

/// A simple identifier (lowercase, digits and `_`), with no quotes to escape,
/// and never `public` (ADR-002).
fn valid_schema(schema: &str) -> bool {
	let mut chars = schema.chars();
	schema != "public"
		&& schema.len() <= 63
		&& chars
			.next()
			.is_some_and(|first| first.is_ascii_lowercase() || first == '_')
		&& chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Opens a pool on the [`SCHEMA`] schema. It fails if it cannot open a
/// connection within `connection_timeout`, so startup does not continue
/// without a database. The error for an invalid URL does not reproduce it: it
/// may carry the password.
pub async fn connect_pool_from_url(
	url: &str,
	settings: PoolSettings,
) -> Result<PgPool, StorageInitError> {
	connect_pool_in_schema(url, SCHEMA, settings).await
}

/// Like [`connect_pool_from_url`] with another schema (tests isolate each case
/// in its own).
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

/// Applies the pending migrations in the schema of the pool.
///
/// Everything happens in **one transaction** with an advisory lock, so two
/// simultaneous startups do not step on each other and a failure leaves no
/// half-applied migrations. Before installing `seaql_migrations` (which lives
/// in the schema) the schema must exist: it is created here if missing. The SQL
/// role and its privileges belong to operations and are not created.
pub async fn migrate(pool: &PgPool) -> Result<(), StorageInitError> {
	run_migrations(pool)
		.await
		.map_err(|error| StorageInitError::Migration(init_detail(&error)))
}

async fn run_migrations(pool: &PgPool) -> Result<(), sea_orm::DbErr> {
	// Raw SQL (ADR-005): this prepares the migrations, and SeaORM expresses
	// neither advisory locks, system catalog lookups nor `CREATE SCHEMA`.
	let txn = pool.db.begin().await?;
	txn.execute_raw(Statement::from_sql_and_values(
		DbBackend::Postgres,
		"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
		[format!("migrations:{}", pool.schema).into()],
	))
	.await?;
	// Only created if missing: `CREATE SCHEMA IF NOT EXISTS` requires the
	// CREATE privilege on the database even when the schema already exists.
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
