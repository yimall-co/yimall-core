//! Transacción con *overlay* sobre el almacén en memoria.

use std::sync::atomic::Ordering;

use async_trait::async_trait;
use tokio::sync::MutexGuard;

use super::store::{Shared, lock_state};
use crate::key_management::application::ports::Transaction;
use crate::key_management::domain::{
	Algorithm, AuditEvent, AuditLog, Key, KeyRepository, KeyStatus, Kid,
};
use crate::outbox::{EventId, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::DomainError;

/// Copia lo que se guarda: el estado, sin eventos pendientes.
fn stored(key: &Key) -> Key {
	let mut copy = key.clone();
	copy.pull_events();
	copy
}

struct KeyOverlay<'a> {
	shared: &'a Shared,
	/// Claves escritas en esta transacción, en orden de escritura.
	pending: Vec<Key>,
}

impl KeyOverlay<'_> {
	/// La vista de la transacción: lo confirmado, con lo pendiente encima.
	fn view(&self) -> Result<Vec<Key>, DomainError> {
		let mut keys = lock_state(&self.shared.state)?.keys.clone();
		for pending in &self.pending {
			match keys.iter_mut().find(|key| key.kid() == pending.kid()) {
				Some(existing) => *existing = pending.clone(),
				None => keys.push(pending.clone()),
			}
		}
		Ok(keys)
	}

	/// ¿Rompe `key` la unicidad de la clave activa o siguiente (NFR-007)?
	/// Equivale a los índices únicos parciales de PostgreSQL.
	fn slot_taken(view: &[Key], key: &Key) -> bool {
		matches!(key.status(), KeyStatus::Active | KeyStatus::Next)
			&& view.iter().any(|other| {
				other.kid() != key.kid()
					&& other.algorithm() == key.algorithm()
					&& other.status() == key.status()
			})
	}

	fn find(&self, algorithm: Algorithm, status: KeyStatus) -> Result<Option<Key>, DomainError> {
		Ok(self
			.view()?
			.into_iter()
			.find(|key| key.algorithm() == algorithm && key.status() == status))
	}

	fn put(&mut self, key: &Key) {
		let copy = stored(key);
		match self.pending.iter_mut().find(|k| k.kid() == copy.kid()) {
			Some(existing) => *existing = copy,
			None => self.pending.push(copy),
		}
	}
}

#[async_trait]
impl KeyRepository for KeyOverlay<'_> {
	async fn get(&self, kid: &Kid) -> Result<Option<Key>, DomainError> {
		Ok(self.view()?.into_iter().find(|key| key.kid() == kid))
	}

	async fn find_active(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError> {
		self.find(algorithm, KeyStatus::Active)
	}

	async fn find_next(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError> {
		self.find(algorithm, KeyStatus::Next)
	}

	async fn insert(&mut self, key: &Key) -> Result<(), DomainError> {
		let view = self.view()?;
		if view.iter().any(|other| other.kid() == key.kid()) || Self::slot_taken(&view, key) {
			return Err(DomainError::conflict(
				"el kid ya existe o ya hay una clave activa o siguiente de ese algoritmo",
			));
		}
		self.put(key);
		Ok(())
	}

	async fn save(&mut self, key: &Key) -> Result<(), DomainError> {
		let view = self.view()?;
		if !view.iter().any(|other| other.kid() == key.kid()) {
			return Err(DomainError::not_found("la clave no existe"));
		}
		if Self::slot_taken(&view, key) {
			return Err(DomainError::conflict(
				"ya hay una clave activa o siguiente de ese algoritmo",
			));
		}
		self.put(key);
		Ok(())
	}
}

struct AuditOverlay {
	pending: Vec<AuditEvent>,
}

#[async_trait]
impl AuditLog for AuditOverlay {
	async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError> {
		self.pending.push(event);
		Ok(())
	}
}

/// Eventos del *outbox* escritos en la transacción: se insertan al confirmar.
struct OutboxOverlay {
	pending: Vec<(EventId, NewOutboxMessage)>,
}

#[async_trait]
impl OutboxWriter for OutboxOverlay {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		let id = EventId::generate()?;
		self.pending.push((id.clone(), message));
		Ok(id)
	}
}

pub(super) struct MemoryTransaction<'a> {
	shared: &'a Shared,
	keys: KeyOverlay<'a>,
	audit: AuditOverlay,
	outbox: OutboxOverlay,
	/// Mantiene tomado el cerrojo de transacciones hasta soltarla.
	_gate: MutexGuard<'a, ()>,
}

impl<'a> MemoryTransaction<'a> {
	pub(super) fn new(shared: &'a Shared, gate: MutexGuard<'a, ()>) -> Self {
		Self {
			shared,
			keys: KeyOverlay {
				shared,
				pending: Vec::new(),
			},
			audit: AuditOverlay {
				pending: Vec::new(),
			},
			outbox: OutboxOverlay {
				pending: Vec::new(),
			},
			_gate: gate,
		}
	}
}

#[async_trait]
impl Transaction for MemoryTransaction<'_> {
	fn keys(&mut self) -> &mut dyn KeyRepository {
		&mut self.keys
	}

	fn audit(&mut self) -> &mut dyn AuditLog {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			shared,
			keys,
			audit,
			outbox,
			_gate,
		} = *self;
		if shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable(
				"fallo de almacenamiento simulado: no se guardó nada",
			));
		}
		let mut state = lock_state(&shared.state)?;
		for pending in keys.pending {
			match state.keys.iter_mut().find(|k| k.kid() == pending.kid()) {
				Some(existing) => *existing = pending,
				None => state.keys.push(pending),
			}
		}
		state.audit.extend(audit.pending);
		for (event_id, message) in outbox.pending {
			shared.outbox.append(event_id, message)?;
		}
		Ok(())
	}
}
