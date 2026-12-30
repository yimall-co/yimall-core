//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL (SeaORM).

use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::OnConflict;
use sea_orm::{
	ActiveValue::{NotSet, Set},
	ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
	Statement,
	prelude::DateTimeUtc,
};

use super::codec::{
	client_from_model, client_to_active, to_datetime, to_timestamp, token_from_model,
	token_to_active,
};
use super::entity::{audit_event, client, initial_access_token, registration_attempt};
use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::session::Session;
use crate::client_registry::application::ports::{RegistrationAttemptLog, Transaction, UnitOfWork};
use crate::client_registry::domain::{
	AuditEvent, AuditLog, Client, ClientId, ClientRepository, InitialAccessToken,
	InitialAccessTokenId, InitialAccessTokenRepository, TokenHash,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::{DomainError, Timestamp};

/// Abre transacciones sobre un pool de conexiones PostgreSQL.
///
/// A diferencia del adaptador en memoria, las transacciones **no** se
/// serializan entre sí: corren en paralelo y la consistencia sale de los
/// bloqueos de fila (`SELECT … FOR UPDATE`) y de un candado consultivo por
/// IP.
#[derive(Clone)]
pub struct PostgresUnitOfWork {
	pool: PgPool,
}

impl PostgresUnitOfWork {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl UnitOfWork for PostgresUnitOfWork {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let session = Arc::new(Session::begin(&self.pool).await?);
		Ok(Box::new(PostgresTransaction {
			clients: PgClients {
				session: Arc::clone(&session),
			},
			tokens: PgInitialAccessTokens {
				session: Arc::clone(&session),
			},
			audit: PgAudit {
				session: Arc::clone(&session),
			},
			attempts: PgRegistrationAttempts {
				session: Arc::clone(&session),
			},
			outbox: PgOutboxWriter {
				session: Arc::clone(&session),
			},
			session,
		}))
	}
}

/// Transacción abierta. Soltarla sin `commit` descarta la transacción
/// (cuando se suelta el último `Arc` de la sesión) y devuelve la conexión al
/// pool.
struct PostgresTransaction {
	clients: PgClients,
	tokens: PgInitialAccessTokens,
	audit: PgAudit,
	attempts: PgRegistrationAttempts,
	outbox: PgOutboxWriter,
	session: Arc<Session>,
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn clients(&mut self) -> &mut dyn ClientRepository {
		&mut self.clients
	}

	fn initial_access_tokens(&mut self) -> &mut dyn InitialAccessTokenRepository {
		&mut self.tokens
	}

	fn audit(&mut self) -> &mut dyn AuditLog {
		&mut self.audit
	}

	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptLog {
		&mut self.attempts
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			clients,
			tokens,
			audit,
			attempts,
			outbox,
			session,
		} = *self;
		// Los repositorios comparten la sesión: se sueltan para poder
		// consumirla al confirmar.
		drop((clients, tokens, audit, attempts, outbox));
		match Arc::try_unwrap(session) {
			Ok(session) => session.commit().await,
			Err(_) => Err(DomainError::unavailable(
				"la transacción sigue en uso: no se guardó nada",
			)),
		}
	}
}

// ---- Clientes -------------------------------------------------------------

struct PgClients {
	session: Arc<Session>,
}

#[async_trait]
impl ClientRepository for PgClients {
	/// Bloquea la fila (`FOR UPDATE`): quien lee dentro de una transacción
	/// lo hace para decidir y escribir (D-37), y otra transacción que lea el
	/// mismo cliente espera a que esta termine.
	async fn get(&self, id: &ClientId) -> Result<Option<Client>, DomainError> {
		let found = self.session.track(
			client::Entity::find_by_id(id.as_str())
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		found.map(client_from_model).transpose()
	}

	/// `ON CONFLICT DO NOTHING` en vez de dejar que PostgreSQL falle: una
	/// violación de clave abortaría la transacción entera, y el `Conflict`
	/// es un resultado esperado que la aplicación puede reintentar (D-44).
	/// Con una inserción concurrente del mismo id, la segunda espera a que
	/// la primera confirme y entonces recibe el conflicto (BR-010).
	async fn insert(&mut self, client: &Client) -> Result<(), DomainError> {
		let row = client_to_active(client)?;
		let inserted = self.session.track(
			client::Entity::insert(row)
				.on_conflict(
					OnConflict::column(client::Column::ClientId)
						.do_nothing()
						.to_owned(),
				)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		if inserted == 0 {
			return Err(DomainError::conflict("el client_id ya existe (BR-010)"));
		}
		Ok(())
	}

	async fn save(&mut self, client: &Client) -> Result<(), DomainError> {
		let mut row = client_to_active(client)?;
		let id = client.snapshot().id.as_str().to_owned();
		row.client_id = NotSet;
		let updated = self.session.track(
			client::Entity::update_many()
				.set(row)
				.filter(client::Column::ClientId.eq(id))
				.exec(self.session.txn())
				.await,
		)?;
		if updated.rows_affected == 0 {
			return Err(DomainError::not_found("el cliente no existe"));
		}
		Ok(())
	}
}

// ---- Initial access tokens ------------------------------------------------

struct PgInitialAccessTokens {
	session: Arc<Session>,
}

#[async_trait]
impl InitialAccessTokenRepository for PgInitialAccessTokens {
	/// `FOR UPDATE`: el consumo de un token es de un solo ganador (D-37,
	/// FR-009, FR-010). Tras esperar, PostgreSQL devuelve la versión que
	/// confirmó la otra transacción.
	async fn get(
		&self,
		id: &InitialAccessTokenId,
	) -> Result<Option<InitialAccessToken>, DomainError> {
		let found = self.session.track(
			initial_access_token::Entity::find_by_id(id.as_str())
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		found.map(token_from_model).transpose()
	}

	async fn find_by_hash(
		&self,
		hash: &TokenHash,
	) -> Result<Option<InitialAccessToken>, DomainError> {
		let found = self.session.track(
			initial_access_token::Entity::find()
				.filter(initial_access_token::Column::TokenHash.eq(hash.as_bytes().to_vec()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		found.map(token_from_model).transpose()
	}

	/// `Conflict` si el id **o** el hash ya existen (D-33): `ON CONFLICT DO
	/// NOTHING` sin objetivo cubre la clave primaria y la restricción única.
	async fn insert(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		let row = token_to_active(token)?;
		let inserted = self.session.track(
			initial_access_token::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		if inserted == 0 {
			return Err(DomainError::conflict(
				"el initial access token ya existe (id o hash repetido)",
			));
		}
		Ok(())
	}

	async fn save(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		let mut row = token_to_active(token)?;
		let id = token.snapshot().id.as_str().to_owned();
		row.id = NotSet;
		let updated = self.session.track(
			initial_access_token::Entity::update_many()
				.set(row)
				.filter(initial_access_token::Column::Id.eq(id))
				.exec(self.session.txn())
				.await,
		)?;
		if updated.rows_affected == 0 {
			return Err(DomainError::not_found("el initial access token no existe"));
		}
		Ok(())
	}
}

// ---- Auditoría ------------------------------------------------------------

struct PgAudit {
	session: Arc<Session>,
}

#[async_trait]
impl AuditLog for PgAudit {
	/// Solo `INSERT`: la tabla rechaza además `UPDATE`, `DELETE` y
	/// `TRUNCATE` con un trigger (NFR-005).
	async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError> {
		let row = audit_event::ActiveModel {
			id: NotSet,
			event_type: Set(event.event_type().as_str().to_owned()),
			occurred_at: Set(to_datetime(event.occurred_at())?),
			actor_kind: Set(event.actor_kind().to_owned()),
			actor_client_id: Set(event.actor_client_id().map(|id| id.as_str().to_owned())),
			subject_kind: Set(event.subject().kind().to_owned()),
			subject_id: Set(event.subject().id().to_owned()),
		};
		self.session.track(
			audit_event::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

// ---- Registros por IP -----------------------------------------------------

struct PgRegistrationAttempts {
	session: Arc<Session>,
}

impl PgRegistrationAttempts {
	/// Serializa a las transacciones que cuentan o anotan registros de la
	/// misma IP hasta que terminen (`pg_advisory_xact_lock`), para que el
	/// «contar y luego anotar» del límite de 5 por hora no tenga carreras
	/// (BR-005). Es reentrante dentro de la transacción.
	///
	/// SQL a mano (ADR-005): SeaORM no expresa los candados consultivos.
	async fn lock_ip(&self, ip_text: &str) -> Result<(), DomainError> {
		self.session.track(
			self.session
				.txn()
				.execute_raw(Statement::from_sql_and_values(
					DbBackend::Postgres,
					"SELECT pg_advisory_xact_lock(\
					 hashtextextended('registration_attempts:' || $1::text, 0))",
					[ip_text.to_owned().into()],
				))
				.await,
		)?;
		Ok(())
	}
}

#[async_trait]
impl RegistrationAttemptLog for PgRegistrationAttempts {
	async fn completed_since(
		&self,
		ip: IpAddr,
		since: Timestamp,
	) -> Result<Vec<Timestamp>, DomainError> {
		let ip_text = ip.to_string();
		self.lock_ip(&ip_text).await?;
		let rows = self.session.track(
			registration_attempt::Entity::find()
				.select_only()
				.column(registration_attempt::Column::CompletedAt)
				.filter(registration_attempt::Column::Ip.eq(ip_text))
				.filter(registration_attempt::Column::CompletedAt.gte(to_datetime(since)?))
				.order_by_asc(registration_attempt::Column::CompletedAt)
				.into_tuple::<DateTimeUtc>()
				.all(self.session.txn())
				.await,
		)?;
		Ok(rows.into_iter().map(to_timestamp).collect())
	}

	async fn record_completed(&mut self, ip: IpAddr, at: Timestamp) -> Result<(), DomainError> {
		let ip_text = ip.to_string();
		self.lock_ip(&ip_text).await?;
		let row = registration_attempt::ActiveModel {
			id: NotSet,
			ip: Set(ip_text),
			completed_at: Set(to_datetime(at)?),
		};
		self.session.track(
			registration_attempt::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}
