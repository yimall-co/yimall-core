//! The storages under test: memory (always) and PostgreSQL (only with
//! `TEST_DATABASE_URL`).

use std::sync::Arc;
use std::time::Duration;

use identity_provider::authentication::application::ports::{
	AuditQueries, LockoutQueries, SessionQueries, UnitOfWork,
};
use identity_provider::authentication::infrastructure::memory::InMemoryStore;
use identity_provider::authentication::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresAuditQueries, PostgresLockoutQueries, PostgresOutboxStore,
	PostgresSessionQueries, PostgresUnitOfWork, connect_pool_in_schema, migrate,
};
use identity_provider::outbox::OutboxStore;
use sea_orm::{
	ConnectionTrait, Database, DbBackend, DbErr, QueryResult, RuntimeErr, Statement, sqlx,
};

/// Variable with the URL of a **test** PostgreSQL database. The user needs
/// permission to create and drop schemas.
pub const DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

/// What a contract function exercises: the write scope and the read side of
/// the same storage.
#[derive(Clone)]
pub struct Stores {
	pub uow: Arc<dyn UnitOfWork>,
	pub queries: Arc<dyn SessionQueries>,
	pub lockout: Arc<dyn LockoutQueries>,
	// Read by the audit suites that share this module.
	#[allow(dead_code)]
	pub audit: Arc<dyn AuditQueries>,
	#[allow(dead_code)]
	pub outbox: Arc<dyn OutboxStore>,
}

pub struct MemoryBackend(InMemoryStore);

impl MemoryBackend {
	pub fn new() -> Self {
		Self(InMemoryStore::new())
	}

	/// The store itself, to inject failures.
	#[allow(dead_code)]
	pub fn store(&self) -> InMemoryStore {
		self.0.clone()
	}

	pub fn stores(&self) -> Stores {
		Stores {
			uow: Arc::new(self.0.clone()),
			queries: Arc::new(self.0.clone()),
			lockout: Arc::new(self.0.clone()),
			audit: Arc::new(self.0.clone()),
			outbox: Arc::new(self.0.outbox()),
		}
	}
}

/// URL of the test database, if defined and not empty (also in `.env.local`).
pub fn test_database_url(test: &str) -> Option<String> {
	// Process variables take priority over `.env.local`.
	let _ = dotenvy::from_filename(".env.local");
	let url = std::env::var(DATABASE_URL_VAR)
		.ok()
		.filter(|url| !url.is_empty());
	if url.is_none() {
		eprintln!(
			"SKIPPED: {test}: {DATABASE_URL_VAR} is not defined, it did not run \
			 against PostgreSQL"
		);
	}
	url
}

/// SQLSTATE of a database error (empty if none).
pub fn sqlstate(error: &DbErr) -> String {
	let (DbErr::Conn(runtime) | DbErr::Exec(runtime) | DbErr::Query(runtime)) = error else {
		return String::new();
	};
	match runtime {
		RuntimeErr::SqlxError(inner) => match inner.as_ref() {
			sqlx::Error::Database(db) => db.code().map(|c| c.to_string()).unwrap_or_default(),
			_ => String::new(),
		},
		_ => String::new(),
	}
}

/// A temporary, migrated PostgreSQL schema. Each test creates its own and
/// drops it when dropped.
pub struct PgBackend {
	admin_url: String,
	pub schema: String,
	pub pool: PgPool,
	uow: PostgresUnitOfWork,
}

impl PgBackend {
	/// `None` (with a message on stderr) if `TEST_DATABASE_URL` is not defined:
	/// the test is skipped.
	pub async fn connect_or_skip(test: &str) -> Option<Self> {
		let url = test_database_url(test)?;
		Some(Self::create(&url).await)
	}

	/// Creates the schema empty and **unmigrated** (to test the migrations).
	pub async fn create_unmigrated(url: &str) -> Self {
		let mut random = [0_u8; 8];
		getrandom::fill(&mut random).expect("system randomness");
		let schema = format!(
			"idp_authn_test_{}",
			random
				.iter()
				.map(|b| format!("{b:02x}"))
				.collect::<String>()
		);
		let admin = Database::connect(url)
			.await
			.expect("administration connection");
		admin
			.execute_unprepared(&format!("CREATE SCHEMA {schema}"))
			.await
			.expect("create the temporary schema");
		let pool = connect_pool_in_schema(
			url,
			&schema,
			PoolSettings {
				max_size: 12,
				connection_timeout: Duration::from_secs(10),
			},
		)
		.await
		.expect("pool");
		Self {
			admin_url: url.to_owned(),
			schema,
			uow: PostgresUnitOfWork::new(pool.clone()),
			pool,
		}
	}

	async fn create(url: &str) -> Self {
		let backend = Self::create_unmigrated(url).await;
		migrate(&backend.pool).await.expect("migrations");
		backend
	}

	pub fn stores(&self) -> Stores {
		Stores {
			uow: Arc::new(self.uow.clone()),
			queries: Arc::new(PostgresSessionQueries::new(self.pool.clone())),
			lockout: Arc::new(PostgresLockoutQueries::new(self.pool.clone())),
			audit: Arc::new(PostgresAuditQueries::new(self.pool.clone())),
			outbox: Arc::new(PostgresOutboxStore::new(self.pool.clone())),
		}
	}

	/// A row of a raw query.
	pub async fn one(&self, sql: &str) -> QueryResult {
		self.pool
			.connection()
			.query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
			.await
			.expect("query")
			.expect("one row")
	}

	/// Runs raw SQL and returns its error, if it fails.
	pub async fn exec(&self, sql: &str) -> Result<(), DbErr> {
		self.pool
			.connection()
			.execute_unprepared(sql)
			.await
			.map(|_| ())
	}

	/// An integer (first column of the first row).
	pub async fn count(&self, sql: &str) -> i64 {
		self.one(sql)
			.await
			.try_get_by_index::<i64>(0)
			.expect("integer")
	}
}

impl Drop for PgBackend {
	fn drop(&mut self) {
		// `Drop` is not async: the cleanup runs in its own thread.
		let (url, schema) = (self.admin_url.clone(), self.schema.clone());
		let _ = std::thread::spawn(move || {
			let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
			else {
				return;
			};
			runtime.block_on(async {
				if let Ok(admin) = Database::connect(url).await {
					let _ = admin
						.execute_unprepared(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
						.await;
				}
			});
		})
		.join();
	}
}
