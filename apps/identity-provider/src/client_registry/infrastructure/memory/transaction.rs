//! Transacción con *overlay* sobre el almacén en memoria.

use async_trait::async_trait;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::Ordering;

use super::store::{Shared, State, lock_state};
use crate::client_registry::application::ports::{RegistrationAttemptLog, Transaction};
use crate::client_registry::domain::{
	AuditEvent, AuditLog, Client, ClientId, ClientRepository, InitialAccessToken,
	InitialAccessTokenId, InitialAccessTokenRepository, TokenHash,
};
use crate::outbox::{EventId, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::{DomainError, Timestamp};
use std::sync::Mutex;
use tokio::sync::MutexGuard;

/// Copia lo que se guarda: el estado, sin eventos pendientes (D-30).
fn stored_client(client: &Client) -> Client {
	let mut copy = client.clone();
	copy.pull_events();
	copy
}

fn stored_token(token: &InitialAccessToken) -> InitialAccessToken {
	let mut copy = token.clone();
	copy.pull_events();
	copy
}

struct ClientOverlay<'a> {
	base: &'a Mutex<State>,
	pending: HashMap<String, Client>,
}

impl ClientOverlay<'_> {
	fn exists(&self, id: &ClientId) -> Result<bool, DomainError> {
		if self.pending.contains_key(id.as_str()) {
			return Ok(true);
		}
		Ok(lock_state(self.base)?.clients.contains_key(id.as_str()))
	}
}

#[async_trait]
impl ClientRepository for ClientOverlay<'_> {
	async fn get(&self, id: &ClientId) -> Result<Option<Client>, DomainError> {
		if let Some(client) = self.pending.get(id.as_str()) {
			return Ok(Some(client.clone()));
		}
		Ok(lock_state(self.base)?.clients.get(id.as_str()).cloned())
	}

	async fn insert(&mut self, client: &Client) -> Result<(), DomainError> {
		if self.exists(client.id())? {
			return Err(DomainError::conflict("el client_id ya existe (BR-010)"));
		}
		self.pending
			.insert(client.id().as_str().to_owned(), stored_client(client));
		Ok(())
	}

	async fn save(&mut self, client: &Client) -> Result<(), DomainError> {
		if !self.exists(client.id())? {
			return Err(DomainError::not_found("el cliente no existe"));
		}
		self.pending
			.insert(client.id().as_str().to_owned(), stored_client(client));
		Ok(())
	}
}

struct TokenOverlay<'a> {
	base: &'a Mutex<State>,
	pending: HashMap<String, InitialAccessToken>,
}

impl TokenOverlay<'_> {
	fn id_exists(&self, id: &InitialAccessTokenId) -> Result<bool, DomainError> {
		if self.pending.contains_key(id.as_str()) {
			return Ok(true);
		}
		Ok(lock_state(self.base)?.tokens.contains_key(id.as_str()))
	}
}

#[async_trait]
impl InitialAccessTokenRepository for TokenOverlay<'_> {
	async fn get(
		&self,
		id: &InitialAccessTokenId,
	) -> Result<Option<InitialAccessToken>, DomainError> {
		if let Some(token) = self.pending.get(id.as_str()) {
			return Ok(Some(token.clone()));
		}
		Ok(lock_state(self.base)?.tokens.get(id.as_str()).cloned())
	}

	async fn find_by_hash(
		&self,
		hash: &TokenHash,
	) -> Result<Option<InitialAccessToken>, DomainError> {
		if let Some(token) = self.pending.values().find(|t| t.token_hash() == hash) {
			return Ok(Some(token.clone()));
		}
		let state = lock_state(self.base)?;
		// Un token ya presente en el overlay se vio arriba con su versión
		// más reciente.
		Ok(state
			.tokens
			.values()
			.find(|t| t.token_hash() == hash && !self.pending.contains_key(t.id().as_str()))
			.cloned())
	}

	async fn insert(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		if self.id_exists(token.id())? || self.find_by_hash(token.token_hash()).await?.is_some() {
			return Err(DomainError::conflict(
				"el initial access token ya existe (id o hash repetido)",
			));
		}
		self.pending
			.insert(token.id().as_str().to_owned(), stored_token(token));
		Ok(())
	}

	async fn save(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
		if !self.id_exists(token.id())? {
			return Err(DomainError::not_found("el initial access token no existe"));
		}
		self.pending
			.insert(token.id().as_str().to_owned(), stored_token(token));
		Ok(())
	}
}

#[derive(Default)]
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

struct AttemptOverlay<'a> {
	base: &'a Mutex<State>,
	pending: Vec<(IpAddr, Timestamp)>,
}

#[async_trait]
impl RegistrationAttemptLog for AttemptOverlay<'_> {
	async fn completed_since(
		&self,
		ip: IpAddr,
		since: Timestamp,
	) -> Result<Vec<Timestamp>, DomainError> {
		let mut found: Vec<Timestamp> = lock_state(self.base)?
			.attempts
			.get(&ip)
			.map(|all| {
				all.iter()
					.copied()
					.filter(|at| !at.is_before(since))
					.collect()
			})
			.unwrap_or_default();
		found.extend(
			self.pending
				.iter()
				.filter(|(pending_ip, at)| *pending_ip == ip && !at.is_before(since))
				.map(|(_, at)| *at),
		);
		Ok(found)
	}

	async fn record_completed(&mut self, ip: IpAddr, at: Timestamp) -> Result<(), DomainError> {
		self.pending.push((ip, at));
		Ok(())
	}
}

/// Eventos del *outbox* escritos en la transacción: se insertan al confirmar.
#[derive(Default)]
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

/// Transacción en curso: tiene el cerrojo de serialización y escribe solo en
/// sus *overlays*; `commit` los aplica de una vez y soltarla los descarta.
pub(super) struct MemoryTransaction<'a> {
	shared: &'a Shared,
	clients: ClientOverlay<'a>,
	tokens: TokenOverlay<'a>,
	audit: AuditOverlay,
	attempts: AttemptOverlay<'a>,
	outbox: OutboxOverlay,
	/// Se suelta al final (después de aplicar o descartar).
	_gate: MutexGuard<'a, ()>,
}

impl<'a> MemoryTransaction<'a> {
	pub(super) fn new(shared: &'a Shared, gate: MutexGuard<'a, ()>) -> Self {
		Self {
			shared,
			clients: ClientOverlay {
				base: &shared.state,
				pending: HashMap::new(),
			},
			tokens: TokenOverlay {
				base: &shared.state,
				pending: HashMap::new(),
			},
			audit: AuditOverlay::default(),
			attempts: AttemptOverlay {
				base: &shared.state,
				pending: Vec::new(),
			},
			outbox: OutboxOverlay::default(),
			_gate: gate,
		}
	}
}

#[async_trait]
impl Transaction for MemoryTransaction<'_> {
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
		if self.shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable(
				"fallo de almacenamiento simulado: no se guardó nada",
			));
		}
		let mut state = lock_state(&self.shared.state)?;
		// Todo bajo un único cerrojo: las consultas ven todo o nada.
		let this = *self;
		state.clients.extend(this.clients.pending);
		state.tokens.extend(this.tokens.pending);
		state.audit.extend(this.audit.pending);
		for (ip, at) in this.attempts.pending {
			state.attempts.entry(ip).or_default().push(at);
		}
		for (event_id, message) in this.outbox.pending {
			this.shared.outbox.append(event_id, message)?;
		}
		Ok(())
	}
}
