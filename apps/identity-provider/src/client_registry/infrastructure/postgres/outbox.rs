//! *Outbox* sobre PostgreSQL (ADR-004): el escritor de la transacción local y
//! el almacén del relay. Las tablas viven en `idp_client_registry`.
//!
//! - **Escritura** ([`PgOutboxWriter`]): `INSERT` en la misma transacción que
//!   el cliente y la auditoría local (FR-102, BR-023).
//! - **Relay** ([`PostgresOutboxStore`]): un lote es una transacción que
//!   reclama las cabezas de agregado con `FOR UPDATE SKIP LOCKED` (ADR-002
//!   permite el bloqueo en mutaciones; aquí solo en la transacción de
//!   escritura del relay). Varias instancias no se pisan: lo reclamado por
//!   una se omite en las demás, y como solo se entrega la cabeza de cada
//!   agregado, tampoco se adelantan sus eventos posteriores.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, LockBehavior, LockType, OnConflict, Query};
use sea_orm::{
	ActiveValue::{NotSet, Set},
	ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select,
};

use super::codec::{to_datetime, to_timestamp};
use super::entity::{outbox_confirmation, outbox_failed_event, outbox_message};
use super::error::{corrupt_data, storage_error};
use super::pool::PgPool;
use super::session::Session;
use crate::outbox::{
	EventId, FailedEvent, NewOutboxMessage, OutboxMessage, OutboxStore, OutboxWriter,
	PendingMessage, RelayBatch,
};
use crate::shared_kernel::{DomainError, Timestamp};

const DELIVERED: &str = "delivered";
const SET_ASIDE: &str = "set_aside";

// ---- Escritura dentro de la transacción local --------------------------------

pub(super) struct PgOutboxWriter {
	pub(super) session: Arc<Session>,
}

#[async_trait]
impl OutboxWriter for PgOutboxWriter {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		let event_id = EventId::generate()?;
		let row = outbox_message::ActiveModel {
			seq: NotSet,
			event_id: Set(event_id.as_str().to_owned()),
			schema_version: Set(i16::try_from(message.schema_version)
				.map_err(|_| DomainError::unavailable("versión de evento fuera de rango"))?),
			event_type: Set(message.event_type),
			aggregate_type: Set(message.aggregate_type),
			aggregate_id: Set(message.aggregate_id),
			payload: Set(message.payload),
			occurred_at: Set(to_datetime(message.occurred_at)?),
			// el valor por omisión de la base: now()
			created_at: NotSet,
		};
		self.session.track(
			outbox_message::Entity::insert(row)
				.exec_without_returning(self.session.txn())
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

fn message_from_model(row: outbox_message::Model) -> Result<OutboxMessage, DomainError> {
	Ok(OutboxMessage {
		seq: row.seq,
		event_id: EventId::parse(&row.event_id)?,
		schema_version: u16::try_from(row.schema_version).map_err(|_| corrupt_data())?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
	})
}

/// Une cada mensaje con los suscriptores que ya lo resolvieron.
fn with_resolved(
	rows: Vec<outbox_message::Model>,
	confirmations: &[outbox_confirmation::Model],
) -> Result<Vec<PendingMessage>, DomainError> {
	rows.into_iter()
		.map(|row| {
			let resolved = confirmations
				.iter()
				.filter(|c| c.event_id == row.event_id)
				.map(|c| c.subscriber.clone())
				.collect();
			Ok(PendingMessage {
				message: message_from_model(row)?,
				resolved,
			})
		})
		.collect()
}

/// Reclamo de las cabezas de agregado con `FOR UPDATE SKIP LOCKED`.
fn claim_query(
	event_types: &[String],
	exclude: &[EventId],
	limit: usize,
) -> Select<outbox_message::Entity> {
	use outbox_message::{Column, Entity};
	let earlier = Alias::new("earlier");
	// La cabeza es el primer evento de los tipos con suscriptores de su
	// agregado; sigue bloqueando a los posteriores aunque esté excluida
	// (espera de reintento) o reclamada por otra instancia.
	let has_earlier = Query::select()
		.expr(Expr::val(1))
		.from_as(Entity, earlier.clone())
		.and_where(
			Expr::col((earlier.clone(), Column::AggregateType))
				.equals((Entity, Column::AggregateType)),
		)
		.and_where(
			Expr::col((earlier.clone(), Column::AggregateId)).equals((Entity, Column::AggregateId)),
		)
		.and_where(Expr::col((earlier.clone(), Column::Seq)).lt(Expr::col((Entity, Column::Seq))))
		.and_where(Expr::col((earlier, Column::EventType)).is_in(event_types.iter().cloned()))
		.to_owned();
	let mut query = Entity::find()
		.filter(Column::EventType.is_in(event_types.iter().cloned()))
		.filter(Expr::exists(has_earlier).not());
	if !exclude.is_empty() {
		query = query.filter(Column::EventId.is_not_in(exclude.iter().map(EventId::as_str)));
	}
	query
		.order_by_asc(Column::Seq)
		.limit(u64::try_from(limit).unwrap_or(u64::MAX))
		.lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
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
			claim_query(event_types, exclude, limit)
				.all(session.txn())
				.await,
		)?;
		let ids: Vec<String> = rows.iter().map(|row| row.event_id.clone()).collect();
		let confirmations = session.track(
			outbox_confirmation::Entity::find()
				.filter(outbox_confirmation::Column::EventId.is_in(ids))
				.all(session.txn())
				.await,
		)?;
		let messages = with_resolved(rows, &confirmations)?;
		Ok(Box::new(PgRelayBatch {
			session: Some(session),
			messages,
		}))
	}

	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError> {
		let rows = outbox_message::Entity::find()
			.order_by_asc(outbox_message::Column::Seq)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let confirmations = outbox_confirmation::Entity::find()
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		with_resolved(rows, &confirmations)
	}

	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError> {
		let rows = outbox_failed_event::Entity::find()
			.order_by_asc(outbox_failed_event::Column::Id)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter()
			.map(|row| {
				Ok(FailedEvent {
					event_id: EventId::parse(&row.event_id)?,
					subscriber: row.subscriber,
					schema_version: u16::try_from(row.schema_version)
						.map_err(|_| corrupt_data())?,
					event_type: row.event_type,
					aggregate_type: row.aggregate_type,
					aggregate_id: row.aggregate_id,
					payload: row.payload,
					occurred_at: to_timestamp(row.occurred_at),
					reason: row.reason,
					failed_at: to_timestamp(row.failed_at),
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
		let row = outbox_confirmation::ActiveModel {
			event_id: Set(event_id.as_str().to_owned()),
			subscriber: Set(subscriber.to_owned()),
			outcome: Set(outcome.to_owned()),
			confirmed_at: Set(to_datetime(at)?),
		};
		session.track(
			outbox_confirmation::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(session.txn())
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
		let row = outbox_failed_event::ActiveModel {
			id: NotSet,
			event_id: Set(event_id.as_str().to_owned()),
			subscriber: Set(subscriber.to_owned()),
			schema_version: Set(i16::try_from(message.schema_version).map_err(|_| corrupt_data())?),
			event_type: Set(message.event_type),
			aggregate_type: Set(message.aggregate_type),
			aggregate_id: Set(message.aggregate_id),
			payload: Set(message.payload),
			occurred_at: Set(to_datetime(message.occurred_at)?),
			reason: Set(reason.to_owned()),
			failed_at: Set(to_datetime(at)?),
		};
		session.track(
			outbox_failed_event::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(session.txn())
				.await,
		)?;
		self.record_confirmation(event_id, subscriber, SET_ASIDE, at)
			.await
	}

	async fn remove(&mut self, event_id: &EventId) -> Result<(), DomainError> {
		let session = self.session()?;
		session.track(
			outbox_message::Entity::delete_many()
				.filter(outbox_message::Column::EventId.eq(event_id.as_str()))
				.exec(session.txn())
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
