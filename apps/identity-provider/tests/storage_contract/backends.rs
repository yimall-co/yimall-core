//! Los almacenamientos bajo prueba: memoria (siempre) y PostgreSQL (solo con
//! `TEST_DATABASE_URL`).

use std::time::Duration;

use identity_provider::client_registry::application::ports::UnitOfWork;
use identity_provider::client_registry::application::queries::ClientQueries;
use identity_provider::client_registry::infrastructure::memory::InMemoryStore;
use identity_provider::client_registry::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresClientQueries, PostgresUnitOfWork, connect_pool, migrate,
};

/// Variable de entorno con la URL de una base PostgreSQL **de pruebas**. El
/// usuario necesita permiso para crear y borrar esquemas.
pub const DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

pub struct MemoryBackend(InMemoryStore);

impl MemoryBackend {
	pub fn new() -> Self {
		Self(InMemoryStore::new())
	}

	pub fn uow(&self) -> &dyn UnitOfWork {
		&self.0
	}

	pub fn queries(&self) -> &dyn ClientQueries {
		&self.0
	}
}

/// Un esquema PostgreSQL temporal y migrado. Cada prueba crea el suyo, así
/// que no comparten datos ni interfieren entre sí; se borra al soltarlo.
pub struct PgBackend {
	admin: postgres::Config,
	schema: String,
	pub config: postgres::Config,
	pub pool: PgPool,
	uow: PostgresUnitOfWork,
	queries: PostgresClientQueries,
}

impl PgBackend {
	/// `None` (con un mensaje claro por stderr) si `TEST_DATABASE_URL` no
	/// está definida: la prueba se omite.
	pub fn connect_or_skip(test: &str) -> Option<Self> {
		// Permite definir `TEST_DATABASE_URL` en `.env.local` (las variables
		// del proceso tienen prioridad; un archivo ausente se ignora).
		let _ = dotenvy::from_filename(".env.local");
		let Some(url) = std::env::var(DATABASE_URL_VAR)
			.ok()
			.filter(|url| !url.is_empty())
		else {
			eprintln!(
				"OMITIDA: {test}: {DATABASE_URL_VAR} no está definida, no se ejecutó \
				 contra PostgreSQL"
			);
			return None;
		};
		Some(Self::create(&url))
	}

	fn create(url: &str) -> Self {
		let admin: postgres::Config = url.parse().expect("TEST_DATABASE_URL válida");
		let mut random = [0_u8; 8];
		getrandom::fill(&mut random).expect("aleatoriedad del sistema");
		let schema = format!(
			"idp_test_{}",
			random
				.iter()
				.map(|b| format!("{b:02x}"))
				.collect::<String>()
		);
		let mut client = admin
			.connect(postgres::NoTls)
			.expect("conexión de administración");
		client
			.batch_execute(&format!("CREATE SCHEMA {schema}"))
			.expect("crear el esquema temporal");

		let mut config = admin.clone();
		config.options(&format!("-c search_path={schema}"));
		let pool = connect_pool(
			config.clone(),
			PoolSettings {
				max_size: 12,
				connection_timeout: Duration::from_secs(10),
			},
		)
		.expect("pool");
		migrate(&pool).expect("migraciones");
		Self {
			admin,
			schema,
			config,
			uow: PostgresUnitOfWork::new(pool.clone()),
			queries: PostgresClientQueries::new(pool.clone()),
			pool,
		}
	}

	pub fn uow(&self) -> &dyn UnitOfWork {
		&self.uow
	}

	pub fn queries(&self) -> &dyn ClientQueries {
		&self.queries
	}

	/// Conexión directa al esquema de la prueba, para SQL crudo.
	pub fn raw(&self) -> postgres::Client {
		self.config
			.connect(postgres::NoTls)
			.expect("conexión directa")
	}
}

impl Drop for PgBackend {
	fn drop(&mut self) {
		if let Ok(mut client) = self.admin.connect(postgres::NoTls) {
			let _ = client.batch_execute(&format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema));
		}
	}
}
