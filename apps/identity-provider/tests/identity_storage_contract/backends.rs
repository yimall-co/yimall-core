//! Los almacenamientos bajo prueba: memoria (siempre) y PostgreSQL (solo con
//! `TEST_DATABASE_URL`).

use std::sync::Arc;
use std::time::Duration;

use identity_provider::identity_and_accounts::application::ports::{
	AccountQuery, AdministratorQuery, UnitOfWork,
};
use identity_provider::identity_and_accounts::infrastructure::IdentityAdapters;
use identity_provider::identity_and_accounts::infrastructure::memory::InMemoryStore;
use identity_provider::identity_and_accounts::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresAccountQueries, PostgresUnitOfWork, connect_pool_in_schema,
	migrate,
};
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

	pub fn uow(&self) -> Arc<dyn UnitOfWork> {
		Arc::new(self.0.clone())
	}

	/// Consultas de lectura del mismo almacén.
	#[allow(dead_code)]
	pub fn queries(&self) -> (Arc<dyn AccountQuery>, Arc<dyn AdministratorQuery>) {
		(Arc::new(self.0.clone()), Arc::new(self.0.clone()))
	}

	/// El almacén (para hacer fallar la próxima confirmación).
	#[allow(dead_code)]
	pub fn store(&self) -> InMemoryStore {
		self.0.clone()
	}

	/// Adaptadores completos (outbox, auditoría y limpieza) sobre el mismo
	/// almacén.
	#[allow(dead_code)]
	pub fn adapters(&self) -> IdentityAdapters {
		// `in_memory()` crea su propio almacén: se rearma sobre este.
		IdentityAdapters::with_unit_of_work(Arc::new(self.0.clone()))
			.with_queries(Arc::new(self.0.clone()), Arc::new(self.0.clone()))
			.with_outbox(Arc::new(self.0.outbox()))
			.with_audit_queries(Arc::new(self.0.clone()))
			.with_housekeeping(Arc::new(self.0.clone()))
	}
}

/// URL de la base de pruebas, si está definida y no vacía (también en
/// `.env.local`).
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
#[allow(dead_code)]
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
	pub pool: PgPool,
	uow: PostgresUnitOfWork,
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
			"idp_ia_test_{}",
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
			uow: PostgresUnitOfWork::new(pool.clone()),
			pool,
		}
	}

	async fn create(url: &str) -> Self {
		let backend = Self::create_unmigrated(url).await;
		migrate(&backend.pool).await.expect("migraciones");
		backend
	}

	pub fn uow(&self) -> Arc<dyn UnitOfWork> {
		Arc::new(self.uow.clone())
	}

	/// Consultas de lectura del mismo esquema.
	#[allow(dead_code)]
	pub fn queries(&self) -> (Arc<dyn AccountQuery>, Arc<dyn AdministratorQuery>) {
		let queries = PostgresAccountQueries::new(self.pool.clone());
		(Arc::new(queries.clone()), Arc::new(queries))
	}

	/// Adaptadores completos (outbox, auditoría y limpieza) sobre el mismo
	/// esquema.
	#[allow(dead_code)]
	pub fn adapters(&self) -> IdentityAdapters {
		IdentityAdapters::postgres(self.pool.clone())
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

	/// Ejecuta SQL crudo y devuelve su error, si falla.
	pub async fn exec(&self, sql: &str) -> Result<(), DbErr> {
		self.pool
			.connection()
			.execute_unprepared(sql)
			.await
			.map(|_| ())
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
