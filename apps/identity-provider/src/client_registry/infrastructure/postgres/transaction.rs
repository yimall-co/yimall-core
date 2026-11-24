//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL.

use std::net::IpAddr;
use std::sync::Arc;

use postgres::types::ToSql;

use super::codec::{
	CLIENT_COLUMNS, ClientRow, TOKEN_COLUMNS, TokenRow, client_from_row, token_from_row,
};
use super::pool::PgPool;
use super::session::Session;
use crate::client_registry::application::ports::{RegistrationAttemptLog, Transaction, UnitOfWork};
use crate::client_registry::domain::{
	AuditEvent, AuditLog, Client, ClientId, ClientRepository, InitialAccessToken,
	InitialAccessTokenId, InitialAccessTokenRepository, TokenHash,
};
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

impl UnitOfWork for PostgresUnitOfWork {
	fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let session = Arc::new(Session::begin(&self.pool)?);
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
			session,
		}))
	}
}

/// Transacción abierta. Soltarla sin `commit` ejecuta `ROLLBACK` (cuando
/// se suelta el último `Arc` de la sesión) y devuelve la conexión al pool.
struct PostgresTransaction {
	clients: PgClients,
	tokens: PgInitialAccessTokens,
	audit: PgAudit,
	attempts: PgRegistrationAttempts,
	session: Arc<Session>,
}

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

	fn commit(self: Box<Self>) -> Result<(), DomainError> {
		self.session.commit()
	}
}

// ---- Clientes -------------------------------------------------------------

struct PgClients {
	session: Arc<Session>,
}

impl ClientRepository for PgClients {
	/// Bloquea la fila (`FOR UPDATE`): quien lee dentro de una transacción
	/// lo hace para decidir y escribir (D-37), y otra transacción que lea el
	/// mismo cliente espera a que esta termine.
	fn get(&self, id: &ClientId) -> Result<Option<Client>, DomainError> {
		let sql = format!("SELECT {CLIENT_COLUMNS} FROM clients WHERE client_id = $1 FOR UPDATE");
		let row = self
			.session
			.run(|client| client.query_opt(sql.as_str(), &[&id.as_str()]))?;
		row.as_ref().map(client_from_row).transpose()
	}

	/// `ON CONFLICT DO NOTHING` en vez de dejar que PostgreSQL falle: una
	/// violación de clave abortaría la transacción entera, y el `Conflict`
	/// es un resultado esperado que la aplicación puede reintentar (D-44).
	/// Con una inserción concurrente del mismo id, la segunda espera a que
	/// la primera confirme y entonces recibe el conflicto (BR-010).
	fn insert(&mut self, client: &Client) -> Result<(), DomainError> {
		let row = ClientRow::from_client(client);
		let inserted = self.session.run(|conn| {
			conn.execute(
				"INSERT INTO clients (client_id, status, trust_level, registration_origin, \
				 issued_at, secret_hash, registration_token_hash, metadata) \
				 VALUES ($1, $2, $3, $4, to_timestamp($5::bigint), $6, $7, $8) \
				 ON CONFLICT (client_id) DO NOTHING",
				&client_params(&row),
			)
		})?;
		if inserted == 0 {
			return Err(DomainError::conflict("el client_id ya existe (BR-010)"));
		}
		Ok(())
	}

	fn save(&mut self, client: &Client) -> Result<(), DomainError> {
		let row = ClientRow::from_client(client);
		let updated = self.session.run(|conn| {
			conn.execute(
				"UPDATE clients SET status = $2, trust_level = $3, registration_origin = $4, \
				 issued_at = to_timestamp($5::bigint), secret_hash = $6, \
				 registration_token_hash = $7, metadata = $8 \
				 WHERE client_id = $1",
				&client_params(&row),
			)
		})?;
		if updated == 0 {
			return Err(DomainError::not_found("el cliente no existe"));
		}
		Ok(())
	}
}

fn client_params(row: &ClientRow) -> [&(dyn ToSql + Sync); 8] {
	[
		&row.client_id,
		&row.status,
		&row.trust_level,
		&row.origin,
		&row.issued_at,
		&row.secret_hash,
		&row.registration_token_hash,
		&row.metadata,
	]
}

// ---- Initial access tokens ------------------------------------------------

struct PgInitialAccessTokens {
	session: Arc<Session>,
}

impl PgInitialAccessTokens {
	fn find_locked(
		&self,
		condition: &str,
		value: &(dyn ToSql + Sync),
	) -> Result<Option<InitialAccessToken>, DomainError> {
		let sql = format!(
			"SELECT {TOKEN_COLUMNS} FROM initial_access_tokens WHERE {condition} FOR UPDATE"
		);
		let row = self
			.session
			.run(|client| client.query_opt(sql.as_str(), &[value]))?;
		row.as_ref().map(token_from_row).transpose()
	}
}

impl InitialAccessTokenRepository for PgInitialAccessTokens {
	/// `FOR UPDATE`: el consumo de un token es de un solo ganador (D-37,
	/// FR-009, FR-010). Tras esperar, PostgreSQL devuelve la versión que
	/// confirmó la otra transacción.
	fn get(&self, id: &InitialAccessTokenId) -> Result<Option<InitialAccessToken>, DomainError> {
		self.find_locked("id = $1", &id.as_str())
	}

	fn find_by_hash(&self, hash: &TokenHash) -> Result<Option<InitialAccessToken>, DomainError> {
		self.find_locked("token_hash = $1", &hash.as_bytes())
	}

	/// `Conflict` si el id **o** el hash ya existen (D-33): `ON CONFLICT DO
	/// NOTHING` sin objetivo cubre la clave primaria y la restricción única.
	fn insert(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		let row = TokenRow::from_token(token);
		let inserted = self.session.run(|conn| {
			conn.execute(
				"INSERT INTO initial_access_tokens \
				 (id, token_hash, issued_at, expires_at, used_at, revoked_at) \
				 VALUES ($1, $2, to_timestamp($3::bigint), to_timestamp($4::bigint), \
				 to_timestamp($5::bigint), to_timestamp($6::bigint)) \
				 ON CONFLICT DO NOTHING",
				&token_params(&row),
			)
		})?;
		if inserted == 0 {
			return Err(DomainError::conflict(
				"el initial access token ya existe (id o hash repetido)",
			));
		}
		Ok(())
	}

	fn save(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		let row = TokenRow::from_token(token);
		let updated = self.session.run(|conn| {
			conn.execute(
				"UPDATE initial_access_tokens SET token_hash = $2, \
				 issued_at = to_timestamp($3::bigint), expires_at = to_timestamp($4::bigint), \
				 used_at = to_timestamp($5::bigint), revoked_at = to_timestamp($6::bigint) \
				 WHERE id = $1",
				&token_params(&row),
			)
		})?;
		if updated == 0 {
			return Err(DomainError::not_found("el initial access token no existe"));
		}
		Ok(())
	}
}

fn token_params(row: &TokenRow) -> [&(dyn ToSql + Sync); 6] {
	[
		&row.id,
		&row.token_hash,
		&row.issued_at,
		&row.expires_at,
		&row.used_at,
		&row.revoked_at,
	]
}

// ---- Auditoría ------------------------------------------------------------

struct PgAudit {
	session: Arc<Session>,
}

impl AuditLog for PgAudit {
	/// Solo `INSERT`: la tabla rechaza además `UPDATE`, `DELETE` y
	/// `TRUNCATE` con un trigger (NFR-005).
	fn append(&mut self, event: AuditEvent) -> Result<(), DomainError> {
		let event_type = event.event_type().as_str();
		let occurred_at = event.occurred_at().epoch_secs();
		let actor_kind = event.actor_kind();
		let actor_client_id = event.actor_client_id().map(|id| id.as_str().to_owned());
		let subject_kind = event.subject().kind();
		let subject_id = event.subject().id();
		self.session.run(|conn| {
			conn.execute(
				"INSERT INTO audit_events \
				 (event_type, occurred_at, actor_kind, actor_client_id, subject_kind, subject_id) \
				 VALUES ($1, to_timestamp($2::bigint), $3, $4, $5, $6)",
				&[
					&event_type,
					&occurred_at,
					&actor_kind,
					&actor_client_id,
					&subject_kind,
					&subject_id,
				],
			)
		})?;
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
	fn lock_ip(&self, ip_text: &str) -> Result<(), DomainError> {
		self.session.run(|conn| {
			conn.execute(
				"SELECT pg_advisory_xact_lock(hashtextextended('registration_attempts:' || $1::text, 0))",
				&[&ip_text],
			)
		})?;
		Ok(())
	}
}

impl RegistrationAttemptLog for PgRegistrationAttempts {
	fn completed_since(&self, ip: IpAddr, since: Timestamp) -> Result<Vec<Timestamp>, DomainError> {
		let ip_text = ip.to_string();
		self.lock_ip(&ip_text)?;
		let since = since.epoch_secs();
		let rows = self.session.run(|conn| {
			conn.query(
				"SELECT EXTRACT(EPOCH FROM completed_at)::bigint AS completed_at \
				 FROM registration_attempts \
				 WHERE ip = $1::text::inet AND completed_at >= to_timestamp($2::bigint) \
				 ORDER BY completed_at",
				&[&ip_text, &since],
			)
		})?;
		rows.iter()
			.map(|row| {
				row.try_get::<_, i64>("completed_at")
					.map(Timestamp::from_epoch_secs)
					.map_err(|_| super::error::corrupt_data())
			})
			.collect()
	}

	fn record_completed(&mut self, ip: IpAddr, at: Timestamp) -> Result<(), DomainError> {
		let ip_text = ip.to_string();
		self.lock_ip(&ip_text)?;
		let at = at.epoch_secs();
		self.session.run(|conn| {
			conn.execute(
				"INSERT INTO registration_attempts (ip, completed_at) \
				 VALUES ($1::text::inet, to_timestamp($2::bigint))",
				&[&ip_text, &at],
			)
		})?;
		Ok(())
	}
}
