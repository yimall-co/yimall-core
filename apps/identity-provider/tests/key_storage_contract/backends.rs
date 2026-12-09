//! Los almacenamientos bajo prueba: memoria (siempre) y PostgreSQL (solo con
//! `TEST_DATABASE_URL`).

use std::time::Duration;

use identity_provider::key_management::application::KeyQueries;
use identity_provider::key_management::application::ports::{KeyMaterialQueries, UnitOfWork};
use identity_provider::key_management::infrastructure::memory::InMemoryStore;
use identity_provider::key_management::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresKeyQueries, PostgresOutboxStore, PostgresUnitOfWork,
	connect_pool_in_schema, migrate,
};
use identity_provider::outbox::{MemoryOutbox, OutboxStore};
use sea_orm::{
	ConnectionTrait, Database, DbBackend, DbErr, QueryResult, RuntimeErr, Statement, sqlx,
};

/// Variable con la URL de una base PostgreSQL **de pruebas**. El usuario
/// necesita permiso para crear y borrar esquemas.
pub const DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

pub struct MemoryBackend(InMemoryStore);

impl MemoryBackend {
	pub fn new() -> Self {
		Self(InMemoryStore::new())
	}

	pub fn uow(&self) -> &dyn UnitOfWork {
		&self.0
	}

	pub fn queries(&self) -> &dyn KeyQueries {
		&self.0
	}

	pub fn material(&self) -> &dyn KeyMaterialQueries {
		&self.0
	}

	/// Un clon del *outbox* en memoria (comparte el estado).
	pub fn outbox(&self) -> MemoryOutbox {
		self.0.outbox()
	}
}

/// URL de la base de pruebas, si está definida (también en `.env.local`).
pub fn test_database_url(test: &str) -> Option<String> {
	// Las variables del proceso tienen prioridad sobre `.env.local`.
	let _ = dotenvy::from_filename(".env.local");
	let url = std::env::var(DATABASE_URL_VAR)
		.ok()
		.filter(|url| !url.is_empty());
	if url.is_none() {
		eprintln!(
			"OMITIDA: {test}: {DATABASE_URL_VAR} no está definida, no se ejecutó \
			 contra PostgreSQL"
		);
	}
	url
}

/// SQLSTATE de un error de la base (vacío si no lo hay).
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

/// Un esquema PostgreSQL temporal y migrado. Cada prueba crea el suyo y lo
/// borra al soltarlo.
pub struct PgBackend {
	admin_url: String,
	pub schema: String,
	pub url: String,
	pub pool: PgPool,
	uow: PostgresUnitOfWork,
	queries: PostgresKeyQueries,
	outbox: PostgresOutboxStore,
}

impl PgBackend {
	/// `None` (con un mensaje por stderr) si `TEST_DATABASE_URL` no está
	/// definida: la prueba se omite.
	pub async fn connect_or_skip(test: &str) -> Option<Self> {
		let url = test_database_url(test)?;
		Some(Self::create(&url).await)
	}

	/// Crea el esquema vacío y **sin migrar** (para probar las migraciones).
	pub async fn create_unmigrated(url: &str) -> Self {
		let mut random = [0_u8; 8];
		getrandom::fill(&mut random).expect("aleatoriedad del sistema");
		let schema = format!(
			"idp_km_test_{}",
			random
				.iter()
				.map(|b| format!("{b:02x}"))
				.collect::<String>()
		);
		let admin = Database::connect(url)
			.await
			.expect("conexión de administración");
		admin
			.execute_unprepared(&format!("CREATE SCHEMA {schema}"))
			.await
			.expect("crear el esquema temporal");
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
			url: url.to_owned(),
			uow: PostgresUnitOfWork::new(pool.clone()),
			queries: PostgresKeyQueries::new(pool.clone()),
			outbox: PostgresOutboxStore::new(pool.clone()),
			pool,
		}
	}

	async fn create(url: &str) -> Self {
		let backend = Self::create_unmigrated(url).await;
		migrate(&backend.pool).await.expect("migraciones");
		backend
	}

	pub fn uow(&self) -> &dyn UnitOfWork {
		&self.uow
	}

	pub fn queries(&self) -> &dyn KeyQueries {
		&self.queries
	}

	pub fn material(&self) -> &dyn KeyMaterialQueries {
		&self.queries
	}

	pub fn outbox(&self) -> &dyn OutboxStore {
		&self.outbox
	}

	/// Otra «instancia» del almacén del relay sobre el mismo esquema.
	pub fn another_outbox(&self) -> PostgresOutboxStore {
		PostgresOutboxStore::new(self.pool.clone())
	}

	/// SQL crudo (varias sentencias) en el esquema de la prueba.
	pub async fn exec(&self, sql: &str) -> Result<(), DbErr> {
		self.pool
			.connection()
			.execute_unprepared(sql)
			.await
			.map(|_| ())
	}

	/// Una fila de una consulta cruda.
	pub async fn one(&self, sql: &str) -> QueryResult {
		self.pool
			.connection()
			.query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
			.await
			.expect("consulta")
			.expect("una fila")
	}

	/// Un entero (primera columna de la primera fila).
	pub async fn count(&self, sql: &str) -> i64 {
		self.one(sql)
			.await
			.try_get_by_index::<i64>(0)
			.expect("entero")
	}
}

impl Drop for PgBackend {
	fn drop(&mut self) {
		// `Drop` no es asíncrono: el borrado corre en un hilo propio.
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
