//! Almacén compartido en memoria.

use async_trait::async_trait;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use super::transaction::MemoryTransaction;
use crate::client_registry::application::ports::{Transaction, UnitOfWork};
use crate::client_registry::application::queries::{
	AuditEventView, ClientDetail, ClientQueries, ClientSummary,
};
use crate::client_registry::domain::{AuditEvent, Client, ClientId, InitialAccessToken};
use crate::outbox::MemoryOutbox;
use crate::shared_kernel::{DomainError, Timestamp};

/// Estado confirmado. Los clientes y tokens se guardan sin eventos
/// pendientes (D-30).
#[derive(Default)]
pub(super) struct State {
	pub(super) clients: HashMap<String, Client>,
	pub(super) tokens: HashMap<String, InitialAccessToken>,
	pub(super) audit: Vec<AuditEvent>,
	pub(super) attempts: HashMap<IpAddr, Vec<Timestamp>>,
}

#[derive(Default)]
pub(super) struct Shared {
	/// Serializa las transacciones (`tokio::sync::Mutex`): se toma en `begin` y se suelta al
	/// confirmar o descartar.
	pub(super) gate: tokio::sync::Mutex<()>,
	/// Estado confirmado. Se bloquea solo el tiempo de una lectura o de
	/// aplicar un `commit`, nunca durante una transacción entera.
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

/// Almacén en memoria: implementa `UnitOfWork` y `ClientQueries`. Clonarlo
/// comparte el estado.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// Solo para pruebas: hace que el próximo `commit` (de cualquier
	/// transacción) falle con `DomainError::Unavailable` sin guardar nada,
	/// para simular un fallo de almacenamiento (SPEC, sección 13). Es de un
	/// solo uso.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}

	/// El *outbox* de este almacén (para el relay y las pruebas). Clonarlo
	/// comparte el estado.
	pub fn outbox(&self) -> MemoryOutbox {
		self.shared.outbox.clone()
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		// Cerrojo asíncrono: esperar turno no bloquea el hilo ni mantiene un
		// guard `std` a través de un `.await`. Protege `()` y no se
		// envenena: soltarlo a mitad de una transacción no deja nada
		// inconsistente.
		let gate = self.shared.gate.lock().await;
		Ok(Box::new(MemoryTransaction::new(&self.shared, gate)))
	}
}

#[async_trait]
impl ClientQueries for InMemoryStore {
	async fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut clients: Vec<&Client> = state.clients.values().collect();
		clients.sort_by(|a, b| {
			a.issued_at()
				.cmp(&b.issued_at())
				.then_with(|| a.id().as_str().cmp(b.id().as_str()))
		});
		Ok(clients
			.into_iter()
			.map(ClientSummary::from_client)
			.collect())
	}

	async fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.clients
			.get(id.as_str())
			.map(ClientDetail::from_client))
	}

	async fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut events: Vec<&AuditEvent> = state.audit.iter().collect();
		// Orden estable: a igual instante, el de inserción (D-17).
		events.sort_by_key(|event| event.occurred_at());
		Ok(events.into_iter().map(AuditEventView::from).collect())
	}
}
