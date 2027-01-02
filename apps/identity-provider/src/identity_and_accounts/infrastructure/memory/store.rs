//! Almacén en memoria: implementa `UnitOfWork`.
//!
//! Una transacción toma un cerrojo asíncrono que serializa a todas (por eso
//! los candados consultivos de la interfaz son aquí un no-op), trabaja sobre
//! una **copia** del estado y solo la publica al confirmar: soltarla sin
//! confirmar es el *rollback*.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use super::repositories::{
	MemAccounts, MemAttempts, MemAudit, MemBackupCodes, MemEmailChanges, MemSecondFactors,
	MemSends, MemVerifications,
};
use crate::identity_and_accounts::application::ports::{
	AUDIT_PAGE_SIZE, AccountAuditQueries, AccountQuery, AccountView, AdministratorQuery,
	AuditEventFilter, AuditEventPage, HousekeepingStore, PurgeReport, Transaction, UnitOfWork,
};
use crate::identity_and_accounts::domain::{
	Account, AccountAuditEvent, AccountAuditRepository, AccountId, AccountRepository,
	AdministratorStanding, BackupCodeRepository, BackupCodeSet, ErasedAccount,
	RegistrationAttemptRepository, RegistrationVerification, SecondFactor, SecondFactorRepository,
	VerificationRepository, VerificationSendRepository,
};
use crate::outbox::{EventId, MemoryOutbox, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::{DomainError, Timestamp};

use crate::identity_and_accounts::domain::{EmailChange, EmailChangeRepository};

/// Un envío contado de un código.
#[derive(Clone)]
pub(super) struct SendRecord {
	pub(super) id: i64,
	pub(super) email: String,
	pub(super) at: Timestamp,
}

/// Estado confirmado.
#[derive(Clone, Default)]
pub(super) struct State {
	pub(super) accounts: Vec<Account>,
	pub(super) erased: Vec<ErasedAccount>,
	pub(super) email_changes: Vec<EmailChange>,
	pub(super) verifications: Vec<RegistrationVerification>,
	pub(super) sends: Vec<SendRecord>,
	pub(super) next_send_id: i64,
	pub(super) attempts: Vec<(String, Timestamp)>,
	pub(super) factors: Vec<SecondFactor>,
	pub(super) backup_sets: Vec<BackupCodeSet>,
	/// Auditoría local, por orden de registro. Solo se añade.
	pub(super) audit: Vec<AccountAuditEvent>,
}

#[derive(Default)]
struct Shared {
	/// Serializa las transacciones: se toma en `begin` y se suelta al
	/// confirmar o descartar.
	gate: Arc<AsyncMutex<()>>,
	state: Mutex<State>,
	/// *Outbox* del contexto (ADR-004): los eventos se insertan al confirmar.
	outbox: MemoryOutbox,
	fail_next_commit: AtomicBool,
}

pub(super) fn lock_state(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, DomainError> {
	state
		.lock()
		.map_err(|_| DomainError::unavailable("el almacén en memoria quedó inutilizable"))
}

/// Almacén en memoria. Clonarlo comparte el estado.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// El *outbox* de este almacén (para el relay y las pruebas). Clonarlo
	/// comparte el estado.
	pub fn outbox(&self) -> MemoryOutbox {
		self.shared.outbox.clone()
	}

	/// Solo para pruebas: hace que el próximo `commit` falle con
	/// `DomainError::Unavailable` sin guardar nada. Es de un solo uso.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let guard = Arc::clone(&self.shared.gate).lock_owned().await;
		let staged = Arc::new(Mutex::new(lock_state(&self.shared.state)?.clone()));
		Ok(Box::new(MemoryTransaction {
			accounts: MemAccounts::new(Arc::clone(&staged)),
			email_changes: MemEmailChanges::new(Arc::clone(&staged)),
			verifications: MemVerifications::new(Arc::clone(&staged)),
			sends: MemSends::new(Arc::clone(&staged)),
			attempts: MemAttempts::new(Arc::clone(&staged)),
			factors: MemSecondFactors::new(Arc::clone(&staged)),
			backup_codes: MemBackupCodes::new(Arc::clone(&staged)),
			audit: MemAudit::new(Arc::clone(&staged)),
			outbox: OutboxOverlay {
				pending: Vec::new(),
			},
			staged,
			shared: Arc::clone(&self.shared),
			_guard: guard,
		}))
	}
}

/// Lecturas sobre el estado **confirmado**, sin tomar el cerrojo de las
/// transacciones (no esperan a quien escribe).
#[async_trait]
impl AccountQuery for InMemoryStore {
	async fn find_by_sub(&self, sub: &AccountId) -> Result<Option<AccountView>, DomainError> {
		Ok(lock_state(&self.shared.state)?
			.accounts
			.iter()
			.find(|account| account.id() == sub)
			.map(AccountView::from_account))
	}
}

#[async_trait]
impl AdministratorQuery for InMemoryStore {
	async fn standing_by_sub(
		&self,
		sub: &AccountId,
	) -> Result<Option<AdministratorStanding>, DomainError> {
		Ok(lock_state(&self.shared.state)?
			.accounts
			.iter()
			.find(|account| account.id() == sub)
			.map(Account::administrator_standing))
	}
}

/// Eventos del *outbox* escritos en la transacción: se insertan al confirmar,
/// junto con el estado.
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

struct MemoryTransaction {
	accounts: MemAccounts,
	email_changes: MemEmailChanges,
	verifications: MemVerifications,
	sends: MemSends,
	attempts: MemAttempts,
	factors: MemSecondFactors,
	backup_codes: MemBackupCodes,
	audit: MemAudit,
	outbox: OutboxOverlay,
	staged: Arc<Mutex<State>>,
	shared: Arc<Shared>,
	_guard: OwnedMutexGuard<()>,
}

#[async_trait]
impl Transaction for MemoryTransaction {
	fn accounts(&mut self) -> &mut dyn AccountRepository {
		&mut self.accounts
	}

	fn email_changes(&mut self) -> &mut dyn EmailChangeRepository {
		&mut self.email_changes
	}

	fn verifications(&mut self) -> &mut dyn VerificationRepository {
		&mut self.verifications
	}

	fn verification_sends(&mut self) -> &mut dyn VerificationSendRepository {
		&mut self.sends
	}

	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptRepository {
		&mut self.attempts
	}

	fn second_factors(&mut self) -> &mut dyn SecondFactorRepository {
		&mut self.factors
	}

	fn backup_codes(&mut self) -> &mut dyn BackupCodeRepository {
		&mut self.backup_codes
	}

	fn audit(&mut self) -> &mut dyn AccountAuditRepository {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		if self.shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable(
				"el almacén en memoria rechazó la confirmación",
			));
		}
		let staged = lock_state(&self.staged)?.clone();
		*lock_state(&self.shared.state)? = staged;
		for (event_id, message) in &self.outbox.pending {
			self.shared
				.outbox
				.append(event_id.clone(), message.clone())?;
		}
		Ok(())
	}
}

fn matches(event: &AccountAuditEvent, filter: &AuditEventFilter) -> bool {
	filter.kind.is_none_or(|kind| event.kind() == kind)
		&& filter
			.subject
			.as_ref()
			.is_none_or(|sub| event.subject() == Some(sub))
		&& filter.ip.is_none_or(|ip| event.ip() == Some(ip))
		&& filter
			.from
			.is_none_or(|from| !event.occurred_at().is_before(from))
		&& filter.to.is_none_or(|to| !event.occurred_at().is_after(to))
}

/// Consulta de la auditoría sobre el estado **confirmado**.
#[async_trait]
impl AccountAuditQueries for InMemoryStore {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		// Más reciente primero; a igual instante, el último registrado.
		let mut found: Vec<(usize, &AccountAuditEvent)> = state
			.audit
			.iter()
			.enumerate()
			.filter(|(_, event)| matches(event, filter))
			.collect();
		found.sort_by(|(ia, a), (ib, b)| {
			b.occurred_at()
				.epoch_secs()
				.cmp(&a.occurred_at().epoch_secs())
				.then(ib.cmp(ia))
		});
		let skip = (page.max(1) as usize - 1).saturating_mul(AUDIT_PAGE_SIZE);
		let events: Vec<AccountAuditEvent> = found
			.iter()
			.skip(skip)
			.take(AUDIT_PAGE_SIZE)
			.map(|(_, event)| (*event).clone())
			.collect();
		let has_more = found.len() > skip + events.len();
		Ok(AuditEventPage { events, has_more })
	}
}

#[async_trait]
impl HousekeepingStore for InMemoryStore {
	async fn purge(
		&self,
		attempts_before: Timestamp,
		sends_before: Timestamp,
		verifications_before: Timestamp,
	) -> Result<PurgeReport, DomainError> {
		// Toma el cerrojo de las transacciones: no pisa a quien escribe.
		let _gate = Arc::clone(&self.shared.gate).lock_owned().await;
		let mut state = lock_state(&self.shared.state)?;
		let attempts = state.attempts.len();
		state
			.attempts
			.retain(|(_, at)| !at.is_before(attempts_before));
		let sends = state.sends.len();
		state.sends.retain(|send| !send.at.is_before(sends_before));
		let verifications = state.verifications.len();
		state
			.verifications
			.retain(|v| !v.issued_at().is_before(verifications_before));
		let email_changes = state.email_changes.len();
		state
			.email_changes
			.retain(|change| !change.issued_at().is_before(verifications_before));
		Ok(PurgeReport {
			registration_attempts: (attempts - state.attempts.len()) as u64,
			verification_sends: (sends - state.sends.len()) as u64,
			verifications: (verifications - state.verifications.len()) as u64,
			email_changes: (email_changes - state.email_changes.len()) as u64,
		})
	}

	async fn due_deletions(
		&self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<AccountId>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut due: Vec<_> = state
			.accounts
			.iter()
			.filter_map(|account| Some((account.deletion()?.due_at, account.id())))
			.filter(|(due_at, _)| !now.is_before(*due_at))
			.collect();
		due.sort_by_key(|(due_at, _)| due_at.epoch_secs());
		Ok(due
			.into_iter()
			.take(limit)
			.map(|(_, id)| id.clone())
			.collect())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[tokio::test]
	async fn a_forced_commit_failure_is_unavailable_and_single_use() {
		let store = InMemoryStore::new();
		store.fail_next_commit();
		let tx = store.begin().await.unwrap();
		assert!(matches!(
			tx.commit().await,
			Err(DomainError::Unavailable { .. })
		));
		store.begin().await.unwrap().commit().await.unwrap();
	}

	#[tokio::test]
	async fn transactions_are_serialized_until_the_previous_one_ends() {
		let store = InMemoryStore::new();
		let first = store.begin().await.unwrap();
		let waiting = tokio::time::timeout(std::time::Duration::from_millis(50), store.begin());
		assert!(waiting.await.is_err(), "la segunda no debe empezar");
		drop(first);
		assert!(store.begin().await.is_ok());
	}
}
