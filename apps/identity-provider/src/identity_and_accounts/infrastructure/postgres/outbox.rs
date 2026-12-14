//! *Outbox* sobre PostgreSQL (ADR-004): el escritor de la transacción local y
//! el almacén del relay. Las tablas viven en `idp_identity_and_accounts`.
//!
//! - **Escritura** ([`PgOutboxWriter`]): `INSERT` en la misma transacción que
//!   el hecho y la auditoría local (FR-107).
//! - **Relay** ([`PostgresOutboxStore`]): un lote es una transacción que
//!   reclama las cabezas de agregado con `FOR UPDATE SKIP LOCKED` (ADR-002
//!   permite el bloqueo en mutaciones; aquí solo en la transacción de
//!   escritura del relay). Varias instancias no se pisan, y como solo se
//!   entrega la cabeza de cada agregado, tampoco se adelantan sus eventos
//!   posteriores. Mismo diseño que el de `key-management`, con SQL crudo.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, QueryResult, Value};

use super::error::storage_error;
use super::pool::PgPool;
use super::repositories::{corrupt, statement, ts};
use super::session::Session;
use crate::outbox::{
	EventId, FailedEvent, NewOutboxMessage, OutboxMessage, OutboxStore, OutboxWriter,
	PendingMessage, RelayBatch,
};
use crate::shared_kernel::{DomainError, Timestamp};

const DELIVERED: &str = "delivered";
const SET_ASIDE: &str = "set_aside";

const MESSAGE_COLUMNS: &str = "seq, event_id, schema_version, event_type, aggregate_type, \
	aggregate_id, payload, extract(epoch FROM occurred_at)::bigint AS occurred_at";

// ---- Escritura dentro de la transacción local --------------------------------

pub(super) struct PgOutboxWriter {
	session: Arc<Session>,
}

impl PgOutboxWriter {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl OutboxWriter for PgOutboxWriter {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		let event_id = EventId::generate()?;
		let version = i16::try_from(message.schema_version)
			.map_err(|_| DomainError::unavailable("versión de evento fuera de rango"))?;
		let s = &self.session;
		s.track(
			s.txn()
				.execute_raw(statement(
					"INSERT INTO outbox (event_id, schema_version, event_type, aggregate_type, \
					 aggregate_id, payload, occurred_at) \
					 VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint))",
					[
						event_id.as_str().to_owned().into(),
						version.into(),
						message.event_type.into(),
						message.aggregate_type.into(),
						message.aggregate_id.into(),
						message.payload.into(),
						message.occurred_at.epoch_secs().into(),
					],
				))
				.await,
		)?;
		Ok(event_id)
	}
}

// ---- Relay ---------------------------------------------------------------------

/// Almacén del relay sobre el pool del contexto.
#[derive(Clone)]
pub struct PostgresOutboxStore {
	pool: PgPool,
}

impl PostgresOutboxStore {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

fn message_from_row(row: &QueryResult) -> Result<OutboxMessage, DomainError> {
	let get = |column: &str| row.try_get_by::<String, _>(column).map_err(|_| corrupt());
	let version: i16 = row.try_get_by("schema_version").map_err(|_| corrupt())?;
	Ok(OutboxMessage {
		seq: row.try_get_by("seq").map_err(|_| corrupt())?,
		event_id: EventId::parse(&get("event_id")?)?,
		schema_version: u16::try_from(version).map_err(|_| corrupt())?,
		event_type: get("event_type")?,
		aggregate_type: get("aggregate_type")?,
		aggregate_id: get("aggregate_id")?,
		payload: row
			.try_get_by::<serde_json::Value, _>("payload")
			.map_err(|_| corrupt())?,
		occurred_at: ts(row.try_get_by("occurred_at").map_err(|_| corrupt())?),
	})
}

/// Parámetros enlazados `$n..` para una lista de textos.
fn placeholders(values: &mut Vec<Value>, items: impl IntoIterator<Item = String>) -> String {
	items
		.into_iter()
		.map(|item| {
			values.push(item.into());
			format!("${}", values.len())
		})
		.collect::<Vec<_>>()
		.join(", ")
}

/// Une cada mensaje con los suscriptores que ya lo resolvieron.
async fn with_resolved<C: ConnectionTrait>(
	db: &C,
	rows: &[QueryResult],
) -> Result<Vec<PendingMessage>, DomainError> {
	let messages = rows
		.iter()
		.map(message_from_row)
		.collect::<Result<Vec<_>, _>>()?;
	if messages.is_empty() {
		return Ok(Vec::new());
	}
	let mut values: Vec<Value> = Vec::new();
	let list = placeholders(
		&mut values,
		messages.iter().map(|m| m.event_id.as_str().to_owned()),
	);
	let confirmations = db
		.query_all_raw(statement(
			&format!(
				"SELECT event_id, subscriber FROM outbox_confirmations WHERE event_id IN ({list})"
			),
			values,
		))
		.await
		.map_err(|error| storage_error(&error))?;
	let resolved: Vec<(String, String)> = confirmations
		.iter()
		.map(|row| {
			Ok((
				row.try_get_by::<String, _>("event_id")
					.map_err(|_| corrupt())?,
				row.try_get_by::<String, _>("subscriber")
					.map_err(|_| corrupt())?,
			))
		})
		.collect::<Result<_, DomainError>>()?;
	Ok(messages
		.into_iter()
		.map(|message| PendingMessage {
			resolved: resolved
				.iter()
				.filter(|(id, _)| id == message.event_id.as_str())
				.map(|(_, subscriber)| subscriber.clone())
				.collect(),
			message,
		})
		.collect())
}

/// SQL de reclamo de cabezas de agregado. Todos los valores van como
/// parámetros enlazados.
fn claim_statement(
	event_types: &[String],
	exclude: &[EventId],
	limit: usize,
) -> sea_orm::Statement {
	let mut values: Vec<Value> = Vec::new();
	let types = placeholders(&mut values, event_types.iter().cloned());
	let excluded = if exclude.is_empty() {
		String::new()
	} else {
		let list = placeholders(&mut values, exclude.iter().map(|id| id.as_str().to_owned()));
		format!("AND o.event_id NOT IN ({list})")
	};
	values.push(i64::try_from(limit).unwrap_or(i64::MAX).into());
	let limit_placeholder = format!("${}", values.len());
	// La cabeza es el primer evento de los tipos con suscriptores de su
	// agregado; sigue bloqueando a los posteriores aunque esté excluida
	// (espera de reintento) o reclamada por otra instancia.
	let sql = format!(
		"SELECT o.seq, o.event_id, o.schema_version, o.event_type, o.aggregate_type, \
		 o.aggregate_id, o.payload, extract(epoch FROM o.occurred_at)::bigint AS occurred_at \
		 FROM outbox o \
		 WHERE o.event_type IN ({types}) {excluded} \
		 AND NOT EXISTS (SELECT 1 FROM outbox e \
			WHERE e.aggregate_type = o.aggregate_type \
			AND e.aggregate_id = o.aggregate_id \
			AND e.seq < o.seq \
			AND e.event_type IN ({types})) \
		 ORDER BY o.seq \
		 LIMIT {limit_placeholder} \
		 FOR UPDATE OF o SKIP LOCKED"
	);
	statement(&sql, values)
}

#[async_trait]
impl OutboxStore for PostgresOutboxStore {
	async fn begin_batch(
		&self,
		event_types: &[String],
		exclude: &[EventId],
		limit: usize,
	) -> Result<Box<dyn RelayBatch + '_>, DomainError> {
		if event_types.is_empty() {
			return Ok(Box::new(PgRelayBatch {
				session: None,
				messages: Vec::new(),
			}));
		}
		let session = Session::begin(&self.pool).await?;
		let rows = session.track(
			session
				.txn()
				.query_all_raw(claim_statement(event_types, exclude, limit))
				.await,
		)?;
		let messages = with_resolved(session.txn(), &rows).await?;
		Ok(Box::new(PgRelayBatch {
			session: Some(session),
			messages,
		}))
	}

	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError> {
		let rows = self
			.pool
			.db()
			.query_all_raw(statement(
				&format!("SELECT {MESSAGE_COLUMNS} FROM outbox ORDER BY seq"),
				[],
			))
			.await
			.map_err(|error| storage_error(&error))?;
		with_resolved(self.pool.db(), &rows).await
	}

	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError> {
		let rows = self
			.pool
			.db()
			.query_all_raw(statement(
				"SELECT event_id, subscriber, schema_version, event_type, aggregate_type, \
				 aggregate_id, payload, extract(epoch FROM occurred_at)::bigint AS occurred_at, \
				 reason, extract(epoch FROM failed_at)::bigint AS failed_at \
				 FROM outbox_failed_events ORDER BY id",
				[],
			))
			.await
			.map_err(|error| storage_error(&error))?;
		rows.iter()
			.map(|row| {
				let text =
					|column: &str| row.try_get_by::<String, _>(column).map_err(|_| corrupt());
				let version: i16 = row.try_get_by("schema_version").map_err(|_| corrupt())?;
				Ok(FailedEvent {
					event_id: EventId::parse(&text("event_id")?)?,
					subscriber: text("subscriber")?,
					schema_version: u16::try_from(version).map_err(|_| corrupt())?,
					event_type: text("event_type")?,
					aggregate_type: text("aggregate_type")?,
					aggregate_id: text("aggregate_id")?,
					payload: row
						.try_get_by::<serde_json::Value, _>("payload")
						.map_err(|_| corrupt())?,
					occurred_at: ts(row.try_get_by("occurred_at").map_err(|_| corrupt())?),
					reason: text("reason")?,
					failed_at: ts(row.try_get_by("failed_at").map_err(|_| corrupt())?),
				})
			})
			.collect()
	}
}

struct PgRelayBatch {
	/// `None` cuando no había tipos con suscriptores: no se abre transacción.
	session: Option<Session>,
	messages: Vec<PendingMessage>,
}

impl PgRelayBatch {
	fn session(&self) -> Result<&Session, DomainError> {
		self.session
			.as_ref()
			.ok_or_else(|| DomainError::unavailable("lote del relay sin transacción"))
	}

	async fn record_confirmation(
		&self,
		event_id: &EventId,
		subscriber: &str,
		outcome: &str,
		at: Timestamp,
	) -> Result<(), DomainError> {
		let session = self.session()?;
		session.track(
			session
				.txn()
				.execute_raw(statement(
					"INSERT INTO outbox_confirmations (event_id, subscriber, outcome, confirmed_at) \
					 VALUES ($1, $2, $3, to_timestamp($4::bigint)) ON CONFLICT DO NOTHING",
					[
						event_id.as_str().to_owned().into(),
						subscriber.to_owned().into(),
						outcome.to_owned().into(),
						at.epoch_secs().into(),
					],
				))
				.await,
		)?;
		Ok(())
	}
}

#[async_trait]
impl RelayBatch for PgRelayBatch {
	fn messages(&self) -> &[PendingMessage] {
		&self.messages
	}

	async fn confirm(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		at: Timestamp,
	) -> Result<(), DomainError> {
		self.record_confirmation(event_id, subscriber, DELIVERED, at)
			.await
	}

	async fn set_aside(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		reason: &str,
		at: Timestamp,
	) -> Result<(), DomainError> {
		let message = self
			.messages
			.iter()
			.find(|pending| pending.message.event_id == *event_id)
			.map(|pending| pending.message.clone())
			.ok_or_else(|| DomainError::not_found("el evento no está en el lote"))?;
		let session = self.session()?;
		session.track(
			session
				.txn()
				.execute_raw(statement(
					"INSERT INTO outbox_failed_events (event_id, subscriber, schema_version, \
					 event_type, aggregate_type, aggregate_id, payload, occurred_at, reason, failed_at) \
					 VALUES ($1, $2, $3, $4, $5, $6, $7, to_timestamp($8::bigint), $9, \
					 to_timestamp($10::bigint)) ON CONFLICT DO NOTHING",
					[
						event_id.as_str().to_owned().into(),
						subscriber.to_owned().into(),
						i16::try_from(message.schema_version)
							.map_err(|_| corrupt())?
							.into(),
						message.event_type.into(),
						message.aggregate_type.into(),
						message.aggregate_id.into(),
						message.payload.into(),
						message.occurred_at.epoch_secs().into(),
						reason.to_owned().into(),
						at.epoch_secs().into(),
					],
				))
				.await,
		)?;
		self.record_confirmation(event_id, subscriber, SET_ASIDE, at)
			.await
	}

	async fn remove(&mut self, event_id: &EventId) -> Result<(), DomainError> {
		let session = self.session()?;
		session.track(
			session
				.txn()
				.execute_raw(statement(
					"DELETE FROM outbox WHERE event_id = $1",
					[event_id.as_str().to_owned().into()],
				))
				.await,
		)?;
		Ok(())
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		match self.session {
			Some(session) => session.commit().await,
			None => Ok(()),
		}
	}

	async fn rollback(self: Box<Self>) -> Result<(), DomainError> {
		match self.session {
			Some(session) => session.rollback().await,
			None => Ok(()),
		}
	}
}
