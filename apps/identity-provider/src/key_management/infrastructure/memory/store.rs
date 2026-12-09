//! Almacén compartido en memoria.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;

use super::transaction::MemoryTransaction;
use crate::key_management::application::ports::{
	KeyMaterialQueries, StoredKeyMaterial, Transaction, UnitOfWork,
};
use crate::key_management::application::{KeyQueries, KeyView};
use crate::key_management::domain::{
	Algorithm, AuditEvent, EncryptedPrivateKey, Key, KeyStatus, Kid,
};
use crate::outbox::MemoryOutbox;
use crate::shared_kernel::DomainError;

/// Estado confirmado. Las claves se guardan sin eventos pendientes.
#[derive(Default)]
pub(super) struct State {
	pub(super) keys: Vec<Key>,
	pub(super) audit: Vec<AuditEvent>,
}

#[derive(Default)]
pub(super) struct Shared {
	/// Serializa las transacciones: se toma en `begin` y se suelta al
	/// confirmar o descartar.
	pub(super) gate: tokio::sync::Mutex<()>,
	pub(super) state: Mutex<State>,
	pub(super) fail_next_commit: AtomicBool,
	/// *Outbox* en memoria: la transacción lo escribe al confirmar.
	pub(super) outbox: MemoryOutbox,
}

/// Bloquea el estado; un cerrojo envenenado se reporta como fallo de
/// almacenamiento.
pub(super) fn lock_state(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, DomainError> {
	state
		.lock()
		.map_err(|_| DomainError::unavailable("el almacén en memoria quedó inutilizable"))
}

/// Almacén en memoria: implementa `UnitOfWork` y `KeyQueries`. Clonarlo
/// comparte el estado.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// Solo para pruebas: hace que el próximo `commit` falle con
	/// `DomainError::Unavailable` sin guardar nada. Es de un solo uso.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}

	/// El *outbox* de este almacén (para el relay y las pruebas). Clonarlo
	/// comparte el estado.
	pub fn outbox(&self) -> MemoryOutbox {
		self.shared.outbox.clone()
	}

	/// Solo para pruebas: el agregado guardado, con su material cifrado (para
	/// inspeccionar la custodia).
	pub fn stored_key(&self, kid: &Kid) -> Option<Key> {
		let state = lock_state(&self.shared.state).ok()?;
		state.keys.iter().find(|key| key.kid() == kid).cloned()
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let gate = self.shared.gate.lock().await;
		Ok(Box::new(MemoryTransaction::new(&self.shared, gate)))
	}
}

#[async_trait]
impl KeyQueries for InMemoryStore {
	async fn list_keys(&self) -> Result<Vec<KeyView>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut views: Vec<KeyView> = state.keys.iter().map(KeyView::from_key).collect();
		views.sort_by(|a, b| {
			a.generated_at
				.cmp(&b.generated_at)
				.then_with(|| a.kid.cmp(&b.kid))
		});
		Ok(views)
	}

	async fn list_audit_events(&self) -> Result<Vec<AuditEvent>, DomainError> {
		// El vector conserva el orden de inserción; la ordenación por
		// instante es estable.
		let state = lock_state(&self.shared.state)?;
		let mut events = state.audit.clone();
		events.sort_by_key(|event| event.occurred_at());
		Ok(events)
	}

	async fn private_material_sample(
		&self,
	) -> Result<Option<(Kid, EncryptedPrivateKey)>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state.keys.iter().find_map(|key| {
			key.private_key()
				.map(|material| (key.kid().clone(), material.clone()))
		}))
	}
}

fn stored_material(key: &Key) -> Option<StoredKeyMaterial> {
	key.private_key().map(|encrypted| StoredKeyMaterial {
		kid: key.kid().clone(),
		algorithm: key.algorithm(),
		status: key.status(),
		encrypted: encrypted.clone(),
	})
}

#[async_trait]
impl KeyMaterialQueries for InMemoryStore {
	async fn active_material(
		&self,
		algorithm: Algorithm,
	) -> Result<Option<StoredKeyMaterial>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.keys
			.iter()
			.filter(|key| key.algorithm() == algorithm && key.status() == KeyStatus::Active)
			.find_map(stored_material))
	}

	async fn material_by_kid(&self, kid: &Kid) -> Result<Option<StoredKeyMaterial>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.keys
			.iter()
			.find(|key| key.kid() == kid)
			.and_then(stored_material))
	}
}
