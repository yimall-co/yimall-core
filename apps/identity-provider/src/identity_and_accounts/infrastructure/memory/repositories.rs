//! Repositorios en memoria sobre la copia de estado de la transacción.
//! Reproducen las restricciones de la base de datos (unicidad del correo y
//! del alias, una verificación por cuenta, token único) para que el contrato
//! sea el mismo en ambos adaptadores.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::store::{SendRecord, State, lock_state};
use crate::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountAuditEvent, AccountAuditRepository, AccountId,
	AccountRepository, AccountState, Alias, BackupCodeRepository, BackupCodeSet, Email,
	ErasedAccount, FactorKind, RegistrationAttemptRepository, RegistrationVerification,
	SecondFactor, SecondFactorRepository, SendReservation, SourceIp, TokenHash,
	VerificationRepository, VerificationSendRepository, WindowUsage,
};
use crate::shared_kernel::{DomainError, Timestamp};

use crate::identity_and_accounts::domain::{EmailChange, EmailChangeRepository};

type Staged = Arc<Mutex<State>>;

pub(super) struct MemAccounts(Staged);
pub(super) struct MemVerifications(Staged);
pub(super) struct MemSends(Staged);
pub(super) struct MemAttempts(Staged);
pub(super) struct MemSecondFactors(Staged);
pub(super) struct MemBackupCodes(Staged);
pub(super) struct MemAudit(Staged);

impl MemAccounts {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemVerifications {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemSends {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemAttempts {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemSecondFactors {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemBackupCodes {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}
impl MemAudit {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

fn alias_key(account: &Account) -> Option<String> {
	account.profile().alias().map(Alias::uniqueness_key)
}

fn occupies_alias(account: &Account) -> bool {
	account.state() != AccountState::Deleted
}

#[async_trait]
impl AccountRepository for MemAccounts {
	async fn lock_email(&mut self, _email: &Email) -> Result<(), DomainError> {
		// Las transacciones en memoria ya están serializadas.
		Ok(())
	}

	async fn lock_administrators(&mut self) -> Result<(), DomainError> {
		// Las transacciones en memoria ya están serializadas.
		Ok(())
	}

	async fn has_administrator(&mut self) -> Result<bool, DomainError> {
		Ok(lock_state(&self.0)?
			.accounts
			.iter()
			.any(|account| account.admin_role().is_granted()))
	}

	async fn has_active_administrator_other_than(
		&mut self,
		id: &AccountId,
	) -> Result<bool, DomainError> {
		Ok(lock_state(&self.0)?.accounts.iter().any(|account| {
			account.id() != id && account.administrator_standing().is_active_administrator()
		}))
	}

	async fn find_by_email(&mut self, email: &Email) -> Result<Option<Account>, DomainError> {
		Ok(lock_state(&self.0)?
			.accounts
			.iter()
			.find(|account| account.email() == email)
			.cloned())
	}

	async fn find_by_id(&mut self, id: &AccountId) -> Result<Option<Account>, DomainError> {
		Ok(lock_state(&self.0)?
			.accounts
			.iter()
			.find(|account| account.id() == id)
			.cloned())
	}

	async fn alias_taken(
		&mut self,
		alias: &Alias,
		except: Option<&AccountId>,
	) -> Result<bool, DomainError> {
		let key = alias.uniqueness_key();
		Ok(lock_state(&self.0)?.accounts.iter().any(|account| {
			occupies_alias(account)
				&& Some(account.id()) != except
				&& alias_key(account).as_deref() == Some(key.as_str())
		}))
	}

	async fn save(&mut self, account: &Account) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		if occupies_alias(account)
			&& let Some(key) = alias_key(account)
			&& state.accounts.iter().any(|other| {
				other.id() != account.id()
					&& occupies_alias(other)
					&& alias_key(other).as_deref() == Some(key.as_str())
			}) {
			return Err(DomainError::conflict(ALIAS_CONFLICT));
		}
		if state
			.accounts
			.iter()
			.any(|other| other.id() != account.id() && other.email() == account.email())
		{
			return Err(DomainError::conflict("email"));
		}
		match state
			.accounts
			.iter_mut()
			.find(|other| other.id() == account.id())
		{
			Some(slot) => *slot = account.clone(),
			None => state.accounts.push(account.clone()),
		}
		Ok(())
	}

	async fn erase(
		&mut self,
		account: &Account,
		erased: &ErasedAccount,
	) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		let id = account.id();
		state.accounts.retain(|other| other.id() != id);
		state.factors.retain(|factor| factor.account_id() != id);
		state.backup_sets.retain(|set| set.account_id() != id);
		state.verifications.retain(|v| v.account_id() != id);
		state
			.email_changes
			.retain(|change| change.account_id() != id);
		state
			.sends
			.retain(|send| send.email != account.email().as_str());
		state.erased.push(erased.clone());
		Ok(())
	}

	async fn find_by_cancel_link(
		&mut self,
		link: &TokenHash,
	) -> Result<Option<Account>, DomainError> {
		Ok(lock_state(&self.0)?
			.accounts
			.iter()
			.find(|account| {
				account
					.deletion()
					.and_then(|deletion| deletion.cancel_link.as_ref())
					.is_some_and(|known| known.matches(link))
			})
			.cloned())
	}

	async fn find_erased(&mut self, id: &AccountId) -> Result<Option<ErasedAccount>, DomainError> {
		Ok(lock_state(&self.0)?
			.erased
			.iter()
			.find(|erased| erased.id() == id)
			.cloned())
	}
}

pub(super) struct MemEmailChanges(Staged);

impl MemEmailChanges {
	pub(super) fn new(staged: Staged) -> Self {
		Self(staged)
	}
}

#[async_trait]
impl EmailChangeRepository for MemEmailChanges {
	async fn find(&mut self, account: &AccountId) -> Result<Option<EmailChange>, DomainError> {
		Ok(lock_state(&self.0)?
			.email_changes
			.iter()
			.find(|change| change.account_id() == account)
			.cloned())
	}

	async fn save(&mut self, change: &EmailChange) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		state
			.email_changes
			.retain(|other| other.account_id() != change.account_id());
		state.email_changes.push(change.clone());
		Ok(())
	}

	async fn delete(&mut self, account: &AccountId) -> Result<(), DomainError> {
		lock_state(&self.0)?
			.email_changes
			.retain(|change| change.account_id() != account);
		Ok(())
	}
}

#[async_trait]
impl VerificationRepository for MemVerifications {
	async fn find_by_browser_token(
		&mut self,
		token: &TokenHash,
	) -> Result<Option<RegistrationVerification>, DomainError> {
		Ok(lock_state(&self.0)?
			.verifications
			.iter()
			.find(|v| v.matches_browser(token))
			.cloned())
	}

	async fn save(&mut self, verification: &RegistrationVerification) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		if state.verifications.iter().any(|other| {
			other.account_id() != verification.account_id()
				&& other.matches_browser(verification.browser_token_hash())
		}) {
			return Err(DomainError::conflict("browser_token"));
		}
		match state
			.verifications
			.iter_mut()
			.find(|other| other.account_id() == verification.account_id())
		{
			Some(slot) => *slot = verification.clone(),
			None => state.verifications.push(verification.clone()),
		}
		Ok(())
	}
}

#[async_trait]
impl VerificationSendRepository for MemSends {
	async fn window(
		&mut self,
		email: &Email,
		since: Timestamp,
	) -> Result<WindowUsage, DomainError> {
		let mut state = lock_state(&self.0)?;
		state
			.sends
			.retain(|send| send.email != email.as_str() || send.at.is_after(since));
		let times = state
			.sends
			.iter()
			.filter(|send| send.email == email.as_str())
			.map(|send| send.at);
		Ok(usage_of(times))
	}

	async fn reserve(
		&mut self,
		email: &Email,
		at: Timestamp,
	) -> Result<SendReservation, DomainError> {
		let mut state = lock_state(&self.0)?;
		state.next_send_id += 1;
		let id = state.next_send_id;
		state.sends.push(SendRecord {
			id,
			email: email.as_str().to_owned(),
			at,
		});
		Ok(SendReservation(id))
	}

	async fn release(&mut self, reservation: SendReservation) -> Result<(), DomainError> {
		lock_state(&self.0)?
			.sends
			.retain(|send| send.id != reservation.0);
		Ok(())
	}
}

#[async_trait]
impl RegistrationAttemptRepository for MemAttempts {
	async fn lock_window(
		&mut self,
		ip: &SourceIp,
		since: Timestamp,
	) -> Result<WindowUsage, DomainError> {
		let mut state = lock_state(&self.0)?;
		state.attempts.retain(|(_, at)| at.is_after(since));
		let ip = ip.to_string();
		let times = state
			.attempts
			.iter()
			.filter(|(known, _)| *known == ip)
			.map(|(_, at)| *at);
		Ok(usage_of(times))
	}

	async fn record(&mut self, ip: &SourceIp, at: Timestamp) -> Result<(), DomainError> {
		lock_state(&self.0)?.attempts.push((ip.to_string(), at));
		Ok(())
	}
}

fn usage_of(times: impl Iterator<Item = Timestamp>) -> WindowUsage {
	let (count, oldest) = times.fold((0_u32, None::<Timestamp>), |(count, oldest), at| {
		(
			count + 1,
			Some(oldest.map_or(at, |known| if at.is_before(known) { at } else { known })),
		)
	});
	WindowUsage { count, oldest }
}

/// Reproduce la clave foránea de la tabla: la cuenta debe existir.
fn require_account(state: &State, id: &AccountId) -> Result<(), DomainError> {
	if state.accounts.iter().any(|account| account.id() == id) {
		Ok(())
	} else {
		Err(DomainError::unavailable(
			"fallo de almacenamiento: la cuenta no existe",
		))
	}
}

#[async_trait]
impl SecondFactorRepository for MemSecondFactors {
	async fn lock_account(&mut self, _account: &AccountId) -> Result<(), DomainError> {
		// Las transacciones en memoria ya están serializadas.
		Ok(())
	}

	async fn find(
		&mut self,
		account: &AccountId,
		kind: FactorKind,
	) -> Result<Option<SecondFactor>, DomainError> {
		Ok(lock_state(&self.0)?
			.factors
			.iter()
			.find(|factor| factor.account_id() == account && factor.kind() == kind)
			.cloned())
	}

	async fn list(&mut self, account: &AccountId) -> Result<Vec<SecondFactor>, DomainError> {
		Ok(lock_state(&self.0)?
			.factors
			.iter()
			.filter(|factor| factor.account_id() == account)
			.cloned()
			.collect())
	}

	async fn save(&mut self, factor: &SecondFactor) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		require_account(&state, factor.account_id())?;
		let mut stored = factor.clone();
		// Lo guardado no arrastra eventos pendientes.
		stored.pull_events();
		match state.factors.iter_mut().find(|other| {
			other.account_id() == factor.account_id() && other.kind() == factor.kind()
		}) {
			Some(slot) => *slot = stored,
			None => state.factors.push(stored),
		}
		Ok(())
	}
}

#[async_trait]
impl BackupCodeRepository for MemBackupCodes {
	async fn find(&mut self, account: &AccountId) -> Result<Option<BackupCodeSet>, DomainError> {
		Ok(lock_state(&self.0)?
			.backup_sets
			.iter()
			.find(|set| set.account_id() == account)
			.cloned())
	}

	async fn save(&mut self, set: &BackupCodeSet) -> Result<(), DomainError> {
		let mut state = lock_state(&self.0)?;
		require_account(&state, set.account_id())?;
		let mut stored = set.clone();
		stored.pull_events();
		state
			.backup_sets
			.retain(|other| other.account_id() != set.account_id());
		state.backup_sets.push(stored);
		Ok(())
	}
}

#[async_trait]
impl AccountAuditRepository for MemAudit {
	async fn append(&mut self, event: &AccountAuditEvent) -> Result<(), DomainError> {
		lock_state(&self.0)?.audit.push(event.clone());
		Ok(())
	}
}
