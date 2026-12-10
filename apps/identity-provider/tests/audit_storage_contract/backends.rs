//! Los almacenamientos bajo prueba: memoria (siempre) y PostgreSQL (solo con
//! `TEST_DATABASE_URL`).

use std::sync::Arc;
use std::time::Duration;

use identity_provider::audit_and_security::application::ports::{
	AlertQueries, AuditEventLog, AuditEventQueries, CentralEventQueries, IpBlockQueries,
	PendingSetStore, StreamQueries, UnitOfWork, WebhookDeliveryStore,
};
use identity_provider::audit_and_security::infrastructure::memory::InMemoryStore;
use identity_provider::audit_and_security::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresAlertQueries, PostgresAuditEvents, PostgresCentralEventQueries,
	PostgresIpBlockQueries, PostgresPendingSetStore, PostgresStreamQueries, PostgresUnitOfWork,
	PostgresWebhookDeliveryStore, connect_pool_in_schema, migrate,
};
use sea_orm::{
	ConnectionTrait, Database, DbBackend, DbErr, QueryResult, RuntimeErr, Statement, sqlx,
};

/// Variable con la URL de una base PostgreSQL **de pruebas**. El usuario
/// necesita permiso para crear y borrar esquemas.
pub const DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

/// Los puertos de almacenamiento de un backend, compartibles entre tareas.
#[derive(Clone)]
pub struct Stores {
	pub uow: Arc<dyn UnitOfWork>,
	pub alerts: Arc<dyn AlertQueries>,
	pub ip_blocks: Arc<dyn IpBlockQueries>,
	pub webhooks: Arc<dyn WebhookDeliveryStore>,
	pub streams: Arc<dyn StreamQueries>,
	pub pending_sets: Arc<dyn PendingSetStore>,
	pub audit: Arc<dyn AuditEventQueries>,
	pub audit_log: Arc<dyn AuditEventLog>,
}

pub struct MemoryBackend(InMemoryStore);

impl MemoryBackend {
	pub fn new() -> Self {
		Self(InMemoryStore::new())
	}

	pub fn uow(&self) -> &dyn UnitOfWork {
		&self.0
	}

	pub fn queries(&self) -> &dyn CentralEventQueries {
		&self.0
	}

	pub fn stores(&self) -> Stores {
		Stores {
			uow: Arc::new(self.0.clone()),
			alerts: Arc::new(self.0.clone()),
			ip_blocks: Arc::new(self.0.clone()),
			webhooks: Arc::new(self.0.clone()),
			streams: Arc::new(self.0.clone()),
			pending_sets: Arc::new(self.0.clone()),
			audit: Arc::new(self.0.clone()),
			audit_log: Arc::new(self.0.clone()),
		}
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
	queries: PostgresCentralEventQueries,
	alerts: PostgresAlertQueries,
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
			"idp_as_test_{}",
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
			queries: PostgresCentralEventQueries::new(pool.clone()),
			alerts: PostgresAlertQueries::new(pool.clone()),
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

	pub fn queries(&self) -> &dyn CentralEventQueries {
		&self.queries
	}

	pub fn stores(&self) -> Stores {
		Stores {
			uow: Arc::new(self.uow.clone()),
			alerts: Arc::new(self.alerts.clone()),
			ip_blocks: Arc::new(PostgresIpBlockQueries::new(self.pool.clone())),
			webhooks: Arc::new(PostgresWebhookDeliveryStore::new(self.pool.clone())),
			streams: Arc::new(PostgresStreamQueries::new(self.pool.clone())),
			pending_sets: Arc::new(PostgresPendingSetStore::new(self.pool.clone())),
			audit: Arc::new(PostgresAuditEvents::new(self.pool.clone())),
			audit_log: Arc::new(PostgresAuditEvents::new(self.pool.clone())),
		}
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
