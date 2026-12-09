//! *Outbox* en memoria: el equivalente en memoria de las tablas de un
//! contexto, para pruebas y desarrollo. Clonarlo comparte el estado.
//!
//! El contexto que lo usa inserta los eventos al **confirmar** su transacción
//! en memoria ([`MemoryOutbox::append`]): así el evento y el cambio del
//! agregado se confirman o se descartan juntos. El lote del relay emula
//! `FOR UPDATE SKIP LOCKED`: lo reclamado no se entrega a otro lote hasta
//! confirmarlo o soltarlo.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;

use super::message::{EventId, NewOutboxMessage, OutboxMessage};
use super::store::{FailedEvent, OutboxStore, PendingMessage, RelayBatch};
use crate::shared_kernel::{DomainError, Timestamp};

struct Row {
	message: OutboxMessage,
	resolved: Vec<String>,
}

#[derive(Default)]
struct State {
	next_seq: i64,
	rows: Vec<Row>,
	failed: Vec<FailedEvent>,
	/// Eventos reclamados por un lote abierto (`SKIP LOCKED`).
	claimed: HashSet<EventId>,
}

/// Estado del *outbox* de un contexto en memoria.
#[derive(Clone, Default)]
pub struct MemoryOutbox {
	state: Arc<Mutex<State>>,
}

fn lock(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, DomainError> {
	state
		.lock()
		.map_err(|_| DomainError::unavailable("el outbox en memoria quedó inutilizable"))
}

impl MemoryOutbox {
	pub fn new() -> Self {
		Self::default()
	}

	/// Inserta un evento ya con su identificador. Es lo que el contexto llama
	/// al confirmar su transacción.
	pub fn append(&self, event_id: EventId, message: NewOutboxMessage) -> Result<(), DomainError> {
		let mut state = lock(&self.state)?;
		state.next_seq += 1;
		let seq = state.next_seq;
		state.rows.push(Row {
			message: OutboxMessage::from_new(seq, event_id, message),
			resolved: Vec::new(),
		});
		Ok(())
	}
}

fn pending_of(row: &Row) -> PendingMessage {
	PendingMessage {
		message: row.message.clone(),
		resolved: row.resolved.clone(),
	}
}

#[async_trait]
impl OutboxStore for MemoryOutbox {
	async fn begin_batch(
		&self,
		event_types: &[String],
		exclude: &[EventId],
		limit: usize,
	) -> Result<Box<dyn RelayBatch + '_>, DomainError> {
		let mut state = lock(&self.state)?;
		let mut messages = Vec::new();
		if !event_types.is_empty() {
			// La cabeza de un agregado es su primer evento pendiente entre los
			// tipos con suscriptores; sigue bloqueando a los posteriores aunque
			// esté reclamada o en espera de reintento.
			let mut seen: HashSet<(String, String)> = HashSet::new();
			let mut heads = Vec::new();
			for row in &state.rows {
				if !event_types.contains(&row.message.event_type) {
					continue;
				}
				let aggregate = (
					row.message.aggregate_type.clone(),
					row.message.aggregate_id.clone(),
				);
				if seen.insert(aggregate)
					&& !exclude.contains(&row.message.event_id)
					&& !state.claimed.contains(&row.message.event_id)
				{
					heads.push(pending_of(row));
				}
			}
			heads.truncate(limit);
			messages = heads;
		}
		for pending in &messages {
			state.claimed.insert(pending.message.event_id.clone());
		}
		Ok(Box::new(MemoryBatch {
			outbox: self.clone(),
			messages,
			operations: Vec::new(),
		}))
	}

	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError> {
		Ok(lock(&self.state)?.rows.iter().map(pending_of).collect())
	}

	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError> {
		Ok(lock(&self.state)?.failed.clone())
	}
}

enum Operation {
	Confirm(EventId, String),
	SetAside {
		event_id: EventId,
		subscriber: String,
		reason: String,
		at: Timestamp,
	},
	Remove(EventId),
}

struct MemoryBatch {
	outbox: MemoryOutbox,
	messages: Vec<PendingMessage>,
	operations: Vec<Operation>,
}

impl Drop for MemoryBatch {
	/// Soltar el lote (con o sin `commit`) libera lo reclamado.
	fn drop(&mut self) {
		if let Ok(mut state) = self.outbox.state.lock() {
			for pending in &self.messages {
				state.claimed.remove(&pending.message.event_id);
			}
		}
	}
}

#[async_trait]
impl RelayBatch for MemoryBatch {
	fn messages(&self) -> &[PendingMessage] {
		&self.messages
	}

	async fn confirm(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		_at: Timestamp,
	) -> Result<(), DomainError> {
		self.operations
			.push(Operation::Confirm(event_id.clone(), subscriber.to_owned()));
		Ok(())
	}

	async fn set_aside(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		reason: &str,
		at: Timestamp,
	) -> Result<(), DomainError> {
		self.operations.push(Operation::SetAside {
			event_id: event_id.clone(),
			subscriber: subscriber.to_owned(),
			reason: reason.to_owned(),
			at,
		});
		Ok(())
	}

	async fn remove(&mut self, event_id: &EventId) -> Result<(), DomainError> {
		self.operations.push(Operation::Remove(event_id.clone()));
		Ok(())
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let mut guard = lock(&self.outbox.state)?;
		let state = &mut *guard;
		for operation in &self.operations {
			match operation {
				Operation::Confirm(event_id, subscriber) => {
					if let Some(row) = state
						.rows
						.iter_mut()
						.find(|row| row.message.event_id == *event_id)
						&& !row.resolved.contains(subscriber)
					{
						row.resolved.push(subscriber.clone());
					}
				}
				Operation::SetAside {
					event_id,
					subscriber,
					reason,
					at,
				} => {
					let Some(row) = state
						.rows
						.iter_mut()
						.find(|row| row.message.event_id == *event_id)
					else {
						continue;
					};
					if !row.resolved.contains(subscriber) {
						row.resolved.push(subscriber.clone());
					}
					let message = row.message.clone();
					let already = state.failed.iter().any(|failed| {
						failed.event_id == *event_id && failed.subscriber == *subscriber
					});
					if !already {
						state.failed.push(FailedEvent {
							event_id: message.event_id,
							subscriber: subscriber.clone(),
							schema_version: message.schema_version,
							event_type: message.event_type,
							aggregate_type: message.aggregate_type,
							aggregate_id: message.aggregate_id,
							payload: message.payload,
							occurred_at: message.occurred_at,
							reason: reason.clone(),
							failed_at: *at,
						});
					}
				}
				Operation::Remove(event_id) => {
					state.rows.retain(|row| row.message.event_id != *event_id);
				}
			}
		}
		Ok(())
	}
}
