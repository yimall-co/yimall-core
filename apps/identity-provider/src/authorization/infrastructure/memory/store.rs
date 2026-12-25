//! In-memory store and its unit of work.
//!
//! A transaction takes an asynchronous lock that serializes all of them (the
//! equivalent of the row locks), works on a **copy** of the state and
//! publishes it on commit: dropping it is the rollback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::authorization::application::ports::{Transaction, UnitOfWork};
use crate::authorization::domain::{
	AccessToken, AccessTokenRepository, AuditEvent, AuditRepository, AuthorizationCode,
	AuthorizationCodeRepository, ClientId, FamilyId, LogoutRequest, LogoutRequestRepository,
	PendingAuthorizationRequest, PendingRequestRepository, RefreshFamily, RefreshFamilyRepository,
	RefreshTokenHash, RevocationScope, SessionId, Subject, TokenAttemptRepository, TokenAttempts,
	UsedAssertion, UsedAssertionRepository,
};
use crate::outbox::{EventId, MemoryOutbox, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::DomainError;

/// Committed state.
#[derive(Clone, Default)]
pub(super) struct State {
	pub(super) pending_requests: Vec<PendingAuthorizationRequest>,
	pub(super) logout_requests: Vec<LogoutRequest>,
	pub(super) codes: Vec<AuthorizationCode>,
	pub(super) access_tokens: Vec<AccessToken>,
	pub(super) families: Vec<RefreshFamily>,
	/// Every refresh token hash ever issued, current or rotated.
	pub(super) token_hashes: Vec<(RefreshTokenHash, FamilyId)>,
	pub(super) assertions: Vec<UsedAssertion>,
	pub(super) attempts: Vec<TokenAttempts>,
	pub(super) audit: Vec<AuditEvent>,
}

#[derive(Default)]
struct Shared {
	gate: Arc<AsyncMutex<()>>,
	state: Mutex<State>,
	outbox: MemoryOutbox,
	fail_next_commit: AtomicBool,
}

/// Cloning shares the state.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// For the relay and the tests.
	pub fn outbox(&self) -> MemoryOutbox {
		self.shared.outbox.clone()
	}

	/// The committed audit trail, in order (tests).
	pub fn audit_events(&self) -> Vec<AuditEvent> {
		self.state()
			.map(|state| state.audit.clone())
			.unwrap_or_default()
	}

	/// Tests only: the next `commit` fails without saving anything.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}

	/// Held by each open transaction.
	pub(super) async fn gate(&self) -> OwnedMutexGuard<()> {
		Arc::clone(&self.shared.gate).lock_owned().await
	}

	pub(super) fn state(&self) -> Result<MutexGuard<'_, State>, DomainError> {
		self.shared
			.state
			.lock()
			.map_err(|_| DomainError::unavailable("the in-memory store became unusable"))
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let guard = self.gate().await;
		let staged = self.state()?.clone();
		Ok(Box::new(MemoryTransaction {
			store: self.clone(),
			staged,
			outbox: Vec::new(),
			_guard: guard,
		}))
	}
}

pub(super) struct MemoryTransaction {
	store: InMemoryStore,
	pub(super) staged: State,
	outbox: Vec<(EventId, NewOutboxMessage)>,
	_guard: OwnedMutexGuard<()>,
}

#[async_trait]
impl OutboxWriter for MemoryTransaction {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		let id = EventId::generate()?;
		self.outbox.push((id.clone(), message));
		Ok(id)
	}
}

#[async_trait]
impl Transaction for MemoryTransaction {
	fn pending_requests(&mut self) -> &mut dyn PendingRequestRepository {
		self
	}
	fn logout_requests(&mut self) -> &mut dyn LogoutRequestRepository {
		self
	}
	fn codes(&mut self) -> &mut dyn AuthorizationCodeRepository {
		self
	}
	fn access_tokens(&mut self) -> &mut dyn AccessTokenRepository {
		self
	}
	fn refresh_families(&mut self) -> &mut dyn RefreshFamilyRepository {
		self
	}
	fn used_assertions(&mut self) -> &mut dyn UsedAssertionRepository {
		self
	}
	fn token_attempts(&mut self) -> &mut dyn TokenAttemptRepository {
		self
	}
	fn audit(&mut self) -> &mut dyn AuditRepository {
		self
	}
	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		self
	}

	// Transactions are already serialized by the gate.
	async fn lock_issuance(
		&mut self,
		_: &ClientId,
		_: Option<&Subject>,
		_: Option<&SessionId>,
	) -> Result<(), DomainError> {
		Ok(())
	}

	async fn lock_revocation(&mut self, _: &RevocationScope) -> Result<(), DomainError> {
		Ok(())
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let shared = Arc::clone(&self.store.shared);
		if shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable("the commit failed"));
		}
		*self.store.state()? = self.staged;
		for (id, message) in self.outbox {
			shared.outbox.append(id, message)?;
		}
		Ok(())
	}
}
