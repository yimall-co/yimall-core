//! `ClientQueries` sobre PostgreSQL.

use super::codec::{CLIENT_COLUMNS, CLIENT_NAME_KEY, client_from_row};
use super::error::{corrupt_data, pool_unavailable, storage_error};
use super::pool::{PgConnection, PgPool};
use crate::client_registry::application::queries::{
	AuditEventView, ClientDetail, ClientQueries, ClientSummary,
};
use crate::client_registry::domain::{ClientId, ClientStatus, RegistrationOrigin, TrustLevel};
use crate::shared_kernel::{DomainError, Timestamp};

/// Consultas de la API de administración.
///
/// Lee el estado confirmado con sentencias sueltas (sin transacción abierta
/// y sin `FOR UPDATE`), así que nunca bloquea a quienes escriben. Devuelve
/// DTOs y jamás hashes ni secretos (NFR-002).
#[derive(Clone)]
pub struct PostgresClientQueries {
	pool: PgPool,
}

impl PostgresClientQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}

	fn connection(&self) -> Result<PgConnection, DomainError> {
		self.pool.get().map_err(|_| pool_unavailable())
	}
}

fn read<T>(result: Result<T, postgres::Error>) -> Result<T, DomainError> {
	result.map_err(|error| storage_error(&error))
}

impl ClientQueries for PostgresClientQueries {
	fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError> {
		let mut conn = self.connection()?;
		// `COLLATE "C"` replica el orden por bytes del adaptador en memoria.
		let rows = read(conn.query(
			"SELECT client_id, metadata ->> $1::text AS client_name, status, trust_level, \
			 registration_origin, EXTRACT(EPOCH FROM issued_at)::bigint AS issued_at \
			 FROM clients ORDER BY issued_at, client_id COLLATE \"C\"",
			&[&CLIENT_NAME_KEY],
		))?;
		rows.iter()
			.map(|row| {
				let text =
					|column: &str| row.try_get::<_, String>(column).map_err(|_| corrupt_data());
				Ok(ClientSummary {
					client_id: ClientId::parse(&text("client_id")?).map_err(|_| corrupt_data())?,
					client_name: row
						.try_get::<_, Option<String>>("client_name")
						.map_err(|_| corrupt_data())?,
					status: ClientStatus::parse(&text("status")?).map_err(|_| corrupt_data())?,
					trust_level: TrustLevel::parse(&text("trust_level")?)
						.map_err(|_| corrupt_data())?,
					origin: RegistrationOrigin::parse(&text("registration_origin")?)
						.map_err(|_| corrupt_data())?,
					registered_at: Timestamp::from_epoch_secs(
						row.try_get::<_, i64>("issued_at")
							.map_err(|_| corrupt_data())?,
					),
				})
			})
			.collect()
	}

	fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError> {
		let mut conn = self.connection()?;
		let sql = format!("SELECT {CLIENT_COLUMNS} FROM clients WHERE client_id = $1");
		let row = read(conn.query_opt(sql.as_str(), &[&id.as_str()]))?;
		row.as_ref()
			.map(|row| client_from_row(row).map(|client| ClientDetail::from_client(&client)))
			.transpose()
	}

	fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError> {
		let mut conn = self.connection()?;
		// A igual instante, el orden de inserción (D-17).
		let rows = read(conn.query(
			"SELECT event_type, EXTRACT(EPOCH FROM occurred_at)::bigint AS occurred_at, \
			 actor_kind, actor_client_id, subject_kind, subject_id \
			 FROM audit_events ORDER BY occurred_at, id",
			&[],
		))?;
		rows.iter()
			.map(|row| {
				let text =
					|column: &str| row.try_get::<_, String>(column).map_err(|_| corrupt_data());
				Ok(AuditEventView {
					event_type: text("event_type")?,
					occurred_at: Timestamp::from_epoch_secs(
						row.try_get::<_, i64>("occurred_at")
							.map_err(|_| corrupt_data())?,
					),
					actor_kind: text("actor_kind")?,
					actor_client_id: row
						.try_get::<_, Option<String>>("actor_client_id")
						.map_err(|_| corrupt_data())?,
					subject_kind: text("subject_kind")?,
					subject_id: text("subject_id")?,
				})
			})
			.collect()
	}
}
