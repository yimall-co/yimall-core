//! Harness of the login flow scenarios (US-001, US-002, US-003, US-010): the
//! real use cases over a storage (memory or PostgreSQL), a manual clock, the
//! provisional in-memory `authorization` and a fake `identity-and-accounts`
//! whose accounts and answers the test controls.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use identity_provider::authentication::application::ports::{
	AccountDirectory, AccountStanding, AccountSummary, AuthenticationOutcome, CodeHashError,
	CodeHasher, CodeVerdict, DirectoryUnavailable, EmailMessage, EmailSendError, EmailSender,
	FactorKind, FactorsError, LeakedPasswordProbe, PasswordChange, PasswordPolicyRule,
	PasswordSetter, PasswordVerification, PasswordVerifier, PendingRequest, PendingRequestId,
	ProbeUnavailable, PromptSet, RecoveryDirectory, RecoveryLookup, SecondFactorGateway,
	SecurityNotice, TotpEnrollment,
};
use identity_provider::authentication::application::{
	LoginCommand, LoginError, LoginFlow, LoginFlowPorts, LoginOutcome, RecoveryContext,
	RecoveryFlow, RecoveryPorts, SecondFactorFlow, SecondFactorPorts, SecurityNotices, StepContext,
};
use identity_provider::authentication::domain::{
	Acr, BrowserId, CodeHash, EmailAddress, PendingLoginHandle, RecoveryHandle, RequestContext,
	RestoredSession, SecretText, Session, SessionCookie, SessionId, SessionSlot, SlotCookie,
	SourceIp, Subject,
};
use identity_provider::authentication::infrastructure::DevEmailSender;
use identity_provider::authentication::infrastructure::memory::{
	InMemoryAuthorization, ManualClock,
};
use identity_provider::shared_kernel::Timestamp;
use sha2::{Digest, Sha256};

use super::backends::Stores;

/// 2026-12-14T10:00:00Z.
pub const T0: i64 = 1_797_242_400;
pub const ANA: &str = "ana@yimall.co";
pub const ANA_PASSWORD: &str = "Camion#2026";
pub const LUIS: &str = "luis@yimall.co";
pub const LUIS_PASSWORD: &str = "Ruta#2026";
pub const IP: &str = "203.0.113.5";

pub fn sub_of(n: u8) -> Subject {
	Subject::restore(&format!("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a{n:02x}")).expect("valid sub")
}

fn normalize(identifier: &str) -> String {
	identifier.trim().to_lowercase()
}

/// How the fake account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeState {
	Active,
	/// Deactivated or pending deletion.
	Inactive,
	/// Not usable: looks like a missing account.
	Pending,
}

/// The code that confirms a TOTP enrollment in the fake.
pub const ENROLL_CODE: &str = "654321";
/// The TOTP code the fake accepts once per account until it is changed.
pub const TOTP_CODE: &str = "492039";

#[derive(Clone)]
struct FakeAccount {
	sub: Subject,
	email: String,
	password: String,
	state: FakeState,
	factors: Vec<FactorKind>,
	totp_code: String,
	totp_used: bool,
	/// Backup codes with their used mark.
	backups: Vec<(String, bool)>,
	totp_pending: bool,
	backup_generated: bool,
	password_changed_at: Option<Timestamp>,
}

/// `identity-and-accounts` as the flow sees it.
#[derive(Default)]
pub struct FakeIdentity {
	accounts: Mutex<HashMap<String, FakeAccount>>,
	pub verify_calls: AtomicUsize,
	/// Calls to the second-factor gateway that check or store something.
	pub factor_calls: AtomicUsize,
	down: AtomicBool,
	delay_millis: std::sync::atomic::AtomicU64,
	next: AtomicUsize,
	/// Makes the generation of backup codes fail.
	pub fail_backup: AtomicBool,
	/// When set, every TOTP check waits here for the others before it answers,
	/// so concurrent callers are all past their earlier steps (tests of the
	/// single-use guards).
	rendezvous: Mutex<Option<Arc<tokio::sync::Barrier>>>,
	/// A TOTP code accepted any number of times (concurrency tests).
	reusable_totp: AtomicBool,
	/// Passwords the fake `SetPassword` treats as leaked (the local list of
	/// `identity-and-accounts`).
	local_leaked: Mutex<Vec<String>>,
	/// Every call to the fake `SetPassword`, with the password it got.
	set_calls: Mutex<Vec<String>>,
	/// See [`FakeIdentity::deactivate_after_next_read`].
	leaving: Mutex<Option<String>>,
	/// See [`FakeIdentity::change_password_after_next_read`].
	changing: Mutex<Option<(String, Timestamp)>>,
	/// The fake `SetPassword` waits this long before answering (ms).
	set_delay_millis: std::sync::atomic::AtomicU64,
	/// The fake `SetPassword` answers `Unavailable` without changing anything.
	pub fail_set: AtomicBool,
	/// The fake recovery lookup keeps answering `Recoverable` for an account
	/// that was deactivated meanwhile (a race between the two ports).
	pub stale_lookup: AtomicBool,
	/// The fake `SetPassword` answers `AccountNotEligible` (the account was
	/// deactivated after the recovery checked it).
	pub refuse_set: AtomicBool,
}

impl FakeIdentity {
	/// Adds an account and returns its `sub`.
	pub fn add(
		&self,
		email: &str,
		password: &str,
		state: FakeState,
		second_factor: bool,
	) -> Subject {
		let n = u8::try_from(self.next.fetch_add(1, Ordering::SeqCst) + 1).expect("few accounts");
		let sub = sub_of(n);
		self.lock().insert(
			normalize(email),
			FakeAccount {
				sub: sub.clone(),
				email: normalize(email),
				password: password.to_owned(),
				state,
				factors: if second_factor {
					vec![FactorKind::Totp]
				} else {
					Vec::new()
				},
				totp_code: TOTP_CODE.to_owned(),
				totp_used: false,
				backups: Vec::new(),
				totp_pending: false,
				backup_generated: false,
				password_changed_at: None,
			},
		);
		sub
	}

	/// Sets the enrolled factors of an account.
	pub fn set_factors(&self, email: &str, factors: &[FactorKind]) {
		if let Some(account) = self.lock().get_mut(&normalize(email)) {
			account.factors = factors.to_vec();
		}
	}

	pub fn factors_of(&self, email: &str) -> Vec<FactorKind> {
		self.lock()
			.get(&normalize(email))
			.map(|account| account.factors.clone())
			.unwrap_or_default()
	}

	pub fn set_backup_codes(&self, email: &str, codes: &[&str]) {
		if let Some(account) = self.lock().get_mut(&normalize(email)) {
			account.backups = codes.iter().map(|c| ((*c).to_owned(), false)).collect();
		}
	}

	/// Were backup codes generated through the gateway for the account?
	pub fn backup_generated(&self, email: &str) -> bool {
		self.lock()
			.get(&normalize(email))
			.is_some_and(|account| account.backup_generated)
	}

	pub fn factor_calls(&self) -> usize {
		self.factor_calls.load(Ordering::SeqCst)
	}

	/// The account is deactivated right after the next time it is read as
	/// active, while whoever read it is still working.
	pub fn deactivate_after_next_read(&self, email: &str) {
		*self.leaving.lock().unwrap_or_else(PoisonError::into_inner) = Some(normalize(email));
	}

	/// The password changes right after the next answer about an account.
	pub fn change_password_after_next_read(&self, email: &str, at: Timestamp) {
		*self.changing.lock().unwrap_or_else(PoisonError::into_inner) =
			Some((normalize(email), at));
	}

	fn leave(&self) {
		let changing = self
			.changing
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.take();
		if let Some((email, at)) = changing {
			self.password_changed(&email, at);
		}
		let leaving = self
			.leaving
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.take();
		if let Some(email) = leaving {
			self.set_state(&email, FakeState::Inactive);
		}
	}

	pub fn set_state(&self, email: &str, state: FakeState) {
		if let Some(account) = self.lock().get_mut(&normalize(email)) {
			account.state = state;
		}
	}

	/// The owner knows of a password change whose notice did not arrive yet.
	pub fn password_changed(&self, email: &str, at: Timestamp) {
		if let Some(account) = self.lock().get_mut(&normalize(email)) {
			account.password_changed_at = Some(at);
		}
	}

	pub fn set_second_factor(&self, email: &str, enrolled: bool) {
		if let Some(account) = self.lock().get_mut(&normalize(email)) {
			account.factors = if enrolled {
				vec![FactorKind::Totp]
			} else {
				Vec::new()
			};
		}
	}

	/// The TOTP code of the accounts serves any number of times.
	pub fn reuse_totp(&self) {
		self.reusable_totp.store(true, Ordering::SeqCst);
	}

	/// The next TOTP checks wait for `parties` callers before answering, and the
	/// code can be used by all of them.
	pub fn meet_at_totp(&self, parties: usize) {
		self.reusable_totp.store(true, Ordering::SeqCst);
		*self
			.rendezvous
			.lock()
			.unwrap_or_else(PoisonError::into_inner) =
			Some(Arc::new(tokio::sync::Barrier::new(parties)));
	}

	/// Marks a password as leaked for the local list of the fake owner.
	pub fn leak_locally(&self, password: &str) {
		self.local_leaked
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(password.to_owned());
	}

	/// The passwords the fake `SetPassword` was asked to set, in order.
	pub fn set_calls(&self) -> Vec<String> {
		self.set_calls
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}

	pub fn set_set_delay(&self, delay: Duration) {
		self.set_delay_millis.store(
			u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
			Ordering::SeqCst,
		);
	}

	/// The stored password of the account (the fake keeps it in clear).
	pub fn password_of(&self, email: &str) -> String {
		self.lock()
			.get(&normalize(email))
			.map(|account| account.password.clone())
			.unwrap_or_default()
	}

	pub fn set_down(&self, down: bool) {
		self.down.store(down, Ordering::SeqCst);
	}

	pub fn set_delay(&self, delay: Duration) {
		self.delay_millis.store(
			u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
			Ordering::SeqCst,
		);
	}

	pub fn calls(&self) -> usize {
		self.verify_calls.load(Ordering::SeqCst)
	}

	fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, FakeAccount>> {
		self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
	}

	async fn latency(&self) {
		let millis = self.delay_millis.load(Ordering::SeqCst);
		if millis > 0 {
			tokio::time::sleep(Duration::from_millis(millis)).await;
		}
	}
}

#[async_trait]
impl PasswordVerifier for FakeIdentity {
	async fn verify(
		&self,
		identifier: &str,
		password: &SecretText,
		_: &RequestContext,
	) -> PasswordVerification {
		self.verify_calls.fetch_add(1, Ordering::SeqCst);
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return PasswordVerification::Unavailable;
		}
		let found = self.lock().get(&normalize(identifier)).cloned();
		self.leave();
		match found {
			Some(account)
				if account.state != FakeState::Pending && account.password == password.expose() =>
			{
				PasswordVerification::Verified {
					sub: account.sub,
					standing: if account.state == FakeState::Active {
						AccountStanding::Active
					} else {
						AccountStanding::Inactive
					},
				}
			}
			_ => PasswordVerification::Rejected,
		}
	}
}

#[async_trait]
impl AccountDirectory for FakeIdentity {
	async fn find(&self, sub: &Subject) -> Result<Option<AccountSummary>, DirectoryUnavailable> {
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(DirectoryUnavailable);
		}
		let found = self
			.lock()
			.values()
			.find(|account| account.sub == *sub && account.state != FakeState::Pending)
			.map(|account| AccountSummary {
				sub: account.sub.clone(),
				email: EmailAddress::parse(&account.email).expect("email"),
				standing: if account.state == FakeState::Active {
					AccountStanding::Active
				} else {
					AccountStanding::Inactive
				},
				password_changed_at: account.password_changed_at,
			});
		self.leave();
		Ok(found)
	}

	async fn has_second_factor(&self, sub: &Subject) -> Result<bool, DirectoryUnavailable> {
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(DirectoryUnavailable);
		}
		Ok(self
			.lock()
			.values()
			.any(|account| account.sub == *sub && !account.factors.is_empty()))
	}
}

#[async_trait]
impl RecoveryDirectory for FakeIdentity {
	async fn find(&self, identifier: &str) -> RecoveryLookup {
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return RecoveryLookup::Unavailable;
		}
		match self.lock().get(&normalize(identifier)) {
			Some(account)
				if account.state == FakeState::Active
					|| self.stale_lookup.load(Ordering::SeqCst) =>
			{
				RecoveryLookup::Recoverable {
					sub: account.sub.clone(),
				}
			}
			_ => RecoveryLookup::NotRecoverable,
		}
	}
}

#[async_trait]
impl PasswordSetter for FakeIdentity {
	async fn set(
		&self,
		sub: &Subject,
		password: &SecretText,
		_: &RequestContext,
	) -> PasswordChange {
		self.set_calls
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(password.expose().to_owned());
		let millis = self.set_delay_millis.load(Ordering::SeqCst);
		if millis > 0 {
			tokio::time::sleep(Duration::from_millis(millis)).await;
		}
		if self.down.load(Ordering::SeqCst) || self.fail_set.load(Ordering::SeqCst) {
			return PasswordChange::Unavailable;
		}
		if self.refuse_set.load(Ordering::SeqCst) {
			return PasswordChange::AccountNotEligible;
		}
		let text = password.expose();
		let mut rules = Vec::new();
		if !(8..=64).contains(&text.chars().count()) {
			rules.push(PasswordPolicyRule::Length);
		}
		if !text.chars().any(char::is_uppercase) {
			rules.push(PasswordPolicyRule::MissingUppercase);
		}
		if !text.chars().any(char::is_lowercase) {
			rules.push(PasswordPolicyRule::MissingLowercase);
		}
		if !text.chars().any(|c| c.is_ascii_digit()) {
			rules.push(PasswordPolicyRule::MissingDigit);
		}
		if !text.chars().any(|c| !c.is_alphanumeric()) {
			rules.push(PasswordPolicyRule::MissingSymbol);
		}
		let leaked = self
			.local_leaked
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.iter()
			.any(|known| known == text);
		let mut accounts = self.lock();
		let Some(account) = accounts
			.values_mut()
			.find(|account| account.sub == *sub && account.state == FakeState::Active)
		else {
			return PasswordChange::AccountNotEligible;
		};
		if !rules.is_empty() {
			return PasswordChange::PolicyViolation(rules);
		}
		if leaked {
			return PasswordChange::LeakedPassword;
		}
		account.password = text.to_owned();
		PasswordChange::Changed
	}
}

/// How the fake leaked-password API behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeMode {
	/// Answers from its list.
	Answer,
	/// Gives no answer (error).
	Fail,
	/// Never answers (the caller's time limit applies).
	Hang,
}

/// The leaked-password API as the recovery sees it.
pub struct FakeProbe {
	leaked: Mutex<Vec<String>>,
	mode: Mutex<ProbeMode>,
	seen: Mutex<Vec<String>>,
}

impl FakeProbe {
	fn new() -> Self {
		Self {
			leaked: Mutex::default(),
			mode: Mutex::new(ProbeMode::Answer),
			seen: Mutex::default(),
		}
	}

	pub fn leak(&self, password: &str) {
		self.leaked
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(password.to_owned());
	}

	pub fn set_mode(&self, mode: ProbeMode) {
		*self.mode.lock().unwrap_or_else(PoisonError::into_inner) = mode;
	}

	/// The passwords it was asked about, in order.
	pub fn seen(&self) -> Vec<String> {
		self.seen
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}
}

#[async_trait]
impl LeakedPasswordProbe for FakeProbe {
	async fn is_leaked(&self, password: &SecretText) -> Result<bool, ProbeUnavailable> {
		self.seen
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(password.expose().to_owned());
		let mode = *self.mode.lock().unwrap_or_else(PoisonError::into_inner);
		match mode {
			ProbeMode::Fail => Err(ProbeUnavailable),
			ProbeMode::Hang => {
				std::future::pending::<()>().await;
				Err(ProbeUnavailable)
			}
			ProbeMode::Answer => Ok(self
				.leaked
				.lock()
				.unwrap_or_else(PoisonError::into_inner)
				.iter()
				.any(|known| known == password.expose())),
		}
	}
}

#[async_trait]
impl SecondFactorGateway for FakeIdentity {
	async fn enrolled(&self, sub: &Subject) -> Result<Vec<FactorKind>, FactorsError> {
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		Ok(self
			.lock()
			.values()
			.find(|account| account.sub == *sub)
			.map(|account| account.factors.clone())
			.unwrap_or_default())
	}

	async fn verify_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		let meeting = self
			.rendezvous
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone();
		if let Some(barrier) = meeting {
			barrier.wait().await;
		}
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let reusable = self.reusable_totp.load(Ordering::SeqCst);
		let mut accounts = self.lock();
		let Some(account) = accounts.values_mut().find(|account| account.sub == *sub) else {
			return Ok(CodeVerdict::Rejected);
		};
		// FR-036: a code already accepted does not serve again.
		if account.factors.contains(&FactorKind::Totp)
			&& !account.totp_used
			&& account.totp_code == code.expose()
		{
			account.totp_used = !reusable;
			Ok(CodeVerdict::Accepted)
		} else {
			Ok(CodeVerdict::Rejected)
		}
	}

	async fn use_backup_code(
		&self,
		sub: &Subject,
		code: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		self.latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let mut accounts = self.lock();
		let Some(account) = accounts.values_mut().find(|account| account.sub == *sub) else {
			return Ok(CodeVerdict::Rejected);
		};
		match account
			.backups
			.iter_mut()
			.find(|(stored, used)| !*used && stored == code.expose())
		{
			Some((_, used)) => {
				*used = true;
				Ok(CodeVerdict::Accepted)
			}
			None => Ok(CodeVerdict::Rejected),
		}
	}

	async fn begin_totp_enrollment(&self, sub: &Subject) -> Result<TotpEnrollment, FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let mut accounts = self.lock();
		let account = accounts
			.values_mut()
			.find(|account| account.sub == *sub)
			.ok_or(FactorsError::AccountNotActive)?;
		if account.factors.contains(&FactorKind::Totp) {
			return Err(FactorsError::AlreadyEnrolled);
		}
		account.totp_pending = true;
		Ok(TotpEnrollment {
			secret: SecretText::new("JBSWY3DPEHPK3PXP"),
			provisioning_uri: SecretText::new(
				"otpauth://totp/Yimall:ana?secret=JBSWY3DPEHPK3PXP&issuer=Yimall",
			),
		})
	}

	async fn confirm_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let mut accounts = self.lock();
		let account = accounts
			.values_mut()
			.find(|account| account.sub == *sub)
			.ok_or(FactorsError::AccountNotActive)?;
		if !account.totp_pending {
			return Err(FactorsError::NoPendingEnrollment);
		}
		if code.expose() == ENROLL_CODE {
			account.totp_pending = false;
			account.totp_used = true;
			account.factors.push(FactorKind::Totp);
			Ok(CodeVerdict::Accepted)
		} else {
			Ok(CodeVerdict::Rejected)
		}
	}

	async fn store_email_factor(
		&self,
		sub: &Subject,
		_: &RequestContext,
	) -> Result<(), FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		if self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let mut accounts = self.lock();
		let account = accounts
			.values_mut()
			.find(|account| account.sub == *sub)
			.ok_or(FactorsError::AccountNotActive)?;
		if !account.factors.contains(&FactorKind::Email) {
			account.factors.push(FactorKind::Email);
		}
		Ok(())
	}

	async fn generate_backup_codes(
		&self,
		sub: &Subject,
		_: &RequestContext,
	) -> Result<Vec<SecretText>, FactorsError> {
		self.factor_calls.fetch_add(1, Ordering::SeqCst);
		if self.fail_backup.load(Ordering::SeqCst) || self.down.load(Ordering::SeqCst) {
			return Err(FactorsError::Unavailable);
		}
		let mut accounts = self.lock();
		let account = accounts
			.values_mut()
			.find(|account| account.sub == *sub)
			.ok_or(FactorsError::AccountNotActive)?;
		let codes: Vec<String> = (0..10).map(|n| format!("respaldo-{n:02}")).collect();
		account.backups = codes.iter().map(|c| (c.clone(), false)).collect();
		account.backup_generated = true;
		Ok(codes.into_iter().map(SecretText::new).collect())
	}
}

/// Hasher of the tests: salted SHA-256 instead of Argon2id. It counts what it
/// does so a test can tell that no hash was paid for.
#[derive(Clone, Default)]
pub struct FastCodeHasher {
	pub hashes: Arc<AtomicUsize>,
	pub verifies: Arc<AtomicUsize>,
}

fn code_digest(salt: &str, code: &str) -> String {
	Sha256::digest(format!("{salt}:{code}"))
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect()
}

#[async_trait]
impl CodeHasher for FastCodeHasher {
	async fn hash(&self, code: &SecretText) -> Result<CodeHash, CodeHashError> {
		self.hashes.fetch_add(1, Ordering::SeqCst);
		let mut salt = [0_u8; 8];
		getrandom::fill(&mut salt).map_err(|_| CodeHashError)?;
		let salt: String = salt.iter().map(|b| format!("{b:02x}")).collect();
		CodeHash::restore(&format!("{salt}${}", code_digest(&salt, code.expose())))
			.map_err(|_| CodeHashError)
	}

	async fn verify(&self, code: &SecretText, hash: &CodeHash) -> Result<bool, CodeHashError> {
		self.verifies.fetch_add(1, Ordering::SeqCst);
		let (salt, digest) = hash.as_str().split_once('$').ok_or(CodeHashError)?;
		Ok(code_digest(salt, code.expose()) == digest)
	}
}

/// Mailbox whose delivery can be made to fail.
pub struct SwitchableMailer {
	pub inner: DevEmailSender,
	pub fail: Arc<AtomicBool>,
	/// Makes every send wait (ms) before it answers.
	pub delay_millis: Arc<std::sync::atomic::AtomicU64>,
	/// Every send that was tried, accepted or not.
	pub attempts: Arc<AtomicUsize>,
}

#[async_trait]
impl EmailSender for SwitchableMailer {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError> {
		self.attempts.fetch_add(1, Ordering::SeqCst);
		let millis = self.delay_millis.load(Ordering::SeqCst);
		if millis > 0 {
			tokio::time::sleep(Duration::from_millis(millis)).await;
		}
		if self.fail.load(Ordering::SeqCst) {
			return Err(EmailSendError);
		}
		self.inner.send(message).await
	}
}

/// The flow over a storage, with everything the tests need to steer it.
pub struct FlowHarness {
	pub flow: LoginFlow,
	pub second_factor: SecondFactorFlow,
	/// The password recovery (US-009); its base flow always sends the security
	/// notices.
	pub recovery: RecoveryFlow,
	/// The base flow of `recovery` (with the notices on).
	pub noticing_flow: LoginFlow,
	pub probe: Arc<FakeProbe>,
	pub mail: DevEmailSender,
	pub fail_mail: Arc<AtomicBool>,
	pub mail_delay: Arc<std::sync::atomic::AtomicU64>,
	/// Sends tried through the mailer, accepted or not.
	pub mail_attempts: Arc<AtomicUsize>,
	pub code_hasher: FastCodeHasher,
	pub stores: Stores,
	pub clock: Arc<ManualClock>,
	pub authorization: InMemoryAuthorization,
	pub identity: Arc<FakeIdentity>,
	/// The session cookies each browser holds, as a real browser would: the
	/// cookie of a slot is replaced when it rotates and kept after the session
	/// closes. Browsers are told apart by the hash of their browser id.
	jar: Mutex<HashMap<String, Vec<SlotCookie>>>,
}

impl FlowHarness {
	pub fn new(stores: Stores) -> Self {
		Self::build(stores, false)
	}

	/// Like [`FlowHarness::new`] but the login and the second factor also send
	/// the security notices of US-011 (new browser, lockout, factor enrolled).
	pub fn noticing(stores: Stores) -> Self {
		Self::build(stores, true)
	}

	fn build(stores: Stores, notices: bool) -> Self {
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let authorization = InMemoryAuthorization::new(clock.clone());
		let identity = Arc::new(FakeIdentity::default());
		let mail = DevEmailSender::new();
		let fail_mail = Arc::new(AtomicBool::new(false));
		let mail_delay = Arc::new(std::sync::atomic::AtomicU64::new(0));
		let mail_attempts = Arc::new(AtomicUsize::new(0));
		let mailer = Arc::new(SwitchableMailer {
			inner: mail.clone(),
			fail: Arc::clone(&fail_mail),
			delay_millis: Arc::clone(&mail_delay),
			attempts: Arc::clone(&mail_attempts),
		});
		let code_hasher = FastCodeHasher::default();
		let plain = LoginFlow::new(LoginFlowPorts {
			unit_of_work: Arc::clone(&stores.uow),
			sessions: Arc::clone(&stores.queries),
			lockout: Arc::clone(&stores.lockout),
			pending: Arc::new(authorization.clone()),
			results: Arc::new(authorization.clone()),
			passwords: identity.clone(),
			directory: identity.clone(),
			clock: clock.clone(),
		});
		let noticing = plain.clone().with_notices(
			SecurityNotices::new(mailer.clone(), identity.clone(), identity.clone())
				.with_timeout(Duration::from_millis(300)),
		);
		let flow = if notices { noticing.clone() } else { plain };
		let second_factor = SecondFactorFlow::new(SecondFactorPorts {
			base: flow.clone(),
			gateway: identity.clone(),
			mailer: mailer.clone(),
			hasher: Arc::new(code_hasher.clone()),
		});
		let probe = Arc::new(FakeProbe::new());
		let recovery = RecoveryFlow::new(RecoveryPorts {
			base: noticing.clone(),
			gateway: identity.clone(),
			directory: identity.clone(),
			setter: identity.clone(),
			probe: probe.clone(),
			mailer,
			hasher: Arc::new(code_hasher.clone()),
		});
		let harness = Self {
			flow,
			second_factor,
			recovery,
			noticing_flow: noticing,
			probe,
			mail,
			fail_mail,
			mail_delay,
			mail_attempts,
			code_hasher,
			stores,
			clock,
			authorization,
			identity,
			jar: Mutex::default(),
		};
		harness
			.identity
			.add(ANA, ANA_PASSWORD, FakeState::Active, false);
		harness
			.identity
			.add(LUIS, LUIS_PASSWORD, FakeState::Active, false);
		harness
	}

	pub fn with_timeout(mut self, timeout: Duration) -> Self {
		self.flow = self.flow.with_dependency_timeout(timeout);
		self
	}

	/// A second-factor flow with another dependency timeout (tests use a short
	/// one).
	pub fn second_factor_with_timeout(&self, timeout: Duration) -> SecondFactorFlow {
		SecondFactorFlow::new(SecondFactorPorts {
			base: self.flow.clone().with_dependency_timeout(timeout),
			gateway: self.identity.clone(),
			mailer: self.mailer(),
			hasher: Arc::new(self.code_hasher.clone()),
		})
	}

	/// The password step of a login that must stop at the second factor or at
	/// the enrollment; returns the handle of the pending login.
	pub async fn password_step(
		&self,
		request: &PendingRequestId,
		identifier: &str,
		password: &str,
		browser: &BrowserId,
	) -> PendingLoginHandle {
		match self.login(request, identifier, password, browser).await {
			Ok(LoginOutcome::SecondFactorRequired { pending })
			| Ok(LoginOutcome::EnrollmentRequired { pending }) => pending,
			other => panic!("expected a pending login, got {other:?}"),
		}
	}

	/// Who asks in the steps after the password.
	pub fn step(
		&self,
		request: &PendingRequestId,
		handle: &PendingLoginHandle,
		browser: &BrowserId,
	) -> StepContext {
		StepContext {
			request_id: request.clone(),
			handle: handle.clone(),
			browser: browser.hash(),
			session_cookies: self.cookies(browser),
			context: RequestContext::none()
				.with_ip(SourceIp::new(IP.parse().expect("ip")))
				.with_user_agent("Mozilla/5.0 (X11; Linux)"),
		}
	}

	/// A mailer over the buffer of the harness, with its switches.
	fn mailer(&self) -> Arc<SwitchableMailer> {
		Arc::new(SwitchableMailer {
			inner: self.mail.clone(),
			fail: Arc::clone(&self.fail_mail),
			delay_millis: Arc::clone(&self.mail_delay),
			attempts: Arc::clone(&self.mail_attempts),
		})
	}

	/// The security notices sent to an address so far, oldest first.
	pub fn notices_of(&self, email: &str) -> Vec<SecurityNotice> {
		use identity_provider::authentication::application::ports::EmailContent;
		self.mail
			.sent()
			.into_iter()
			.filter(|message| message.recipient.as_str() == normalize(email))
			.filter_map(|message| match message.content {
				EmailContent::SecurityNotice(notice) => Some(notice),
				EmailContent::OneTimeCode { .. } => None,
			})
			.collect()
	}

	/// A recovery flow like `recovery` whose dependencies have another timeout
	/// (tests use a short one).
	pub fn recovery_with_timeout(&self, timeout: Duration) -> RecoveryFlow {
		self.recovery_over(self.noticing_flow.clone().with_dependency_timeout(timeout))
	}

	/// A recovery flow over `base`, with the fakes of the harness.
	pub fn recovery_over(&self, base: LoginFlow) -> RecoveryFlow {
		RecoveryFlow::new(RecoveryPorts {
			base,
			gateway: self.identity.clone(),
			directory: self.identity.clone(),
			setter: self.identity.clone(),
			probe: self.probe.clone(),
			mailer: self.mailer(),
			hasher: Arc::new(self.code_hasher.clone()),
		})
	}

	/// A recovery flow like `recovery` over another storage (tests make it
	/// fail on demand).
	pub fn recovery_over_storage(
		&self,
		unit_of_work: Arc<dyn identity_provider::authentication::application::ports::UnitOfWork>,
	) -> RecoveryFlow {
		let mailer = self.mailer();
		let base = LoginFlow::new(LoginFlowPorts {
			unit_of_work,
			sessions: Arc::clone(&self.stores.queries),
			lockout: Arc::clone(&self.stores.lockout),
			pending: Arc::new(self.authorization.clone()),
			results: Arc::new(self.authorization.clone()),
			passwords: self.identity.clone(),
			directory: self.identity.clone(),
			clock: self.clock.clone(),
		})
		.with_notices(
			SecurityNotices::new(mailer, self.identity.clone(), self.identity.clone())
				.with_timeout(Duration::from_millis(300)),
		);
		self.recovery_over(base)
	}

	/// Who asks in the steps of the recovery after its code.
	pub fn recovery_step(
		&self,
		request: &PendingRequestId,
		handle: &RecoveryHandle,
		browser: &BrowserId,
	) -> RecoveryContext {
		RecoveryContext {
			request_id: request.clone(),
			handle: handle.clone(),
			browser: browser.hash(),
			session_cookies: self.cookies(browser),
			context: RequestContext::none()
				.with_ip(SourceIp::new(IP.parse().expect("ip")))
				.with_user_agent("Mozilla/5.0 (X11; Linux)"),
		}
	}

	/// Codes mailed to an address so far, oldest first.
	pub fn mailed_codes(&self, email: &str) -> Vec<String> {
		use identity_provider::authentication::application::ports::EmailContent;
		self.mail
			.sent()
			.into_iter()
			.filter(|message| message.recipient.as_str() == normalize(email))
			.filter_map(|message| match message.content {
				EmailContent::OneTimeCode { code, .. } => Some(code.expose().to_owned()),
				EmailContent::SecurityNotice(_) => None,
			})
			.collect()
	}

	pub fn last_code(&self, email: &str) -> String {
		self.mailed_codes(email).pop().expect("a code was mailed")
	}

	pub fn advance(&self, secs: i64) {
		self.clock.advance_secs(secs);
	}

	pub fn now(&self) -> Timestamp {
		use identity_provider::authentication::application::ports::Clock;
		self.clock.now()
	}

	pub fn sub(&self, email: &str) -> Subject {
		self.identity
			.lock()
			.get(&normalize(email))
			.expect("account")
			.sub
			.clone()
	}

	/// A pending request with `prompt` and no other parameter.
	pub fn request(&self, id: &str, prompt: &str) -> PendingRequestId {
		self.request_with(id, |request| request.prompt = PromptSet::parse(prompt))
	}

	pub fn request_with(
		&self,
		id: &str,
		edit: impl FnOnce(&mut PendingRequest),
	) -> PendingRequestId {
		let id = PendingRequestId::parse(id).expect("id");
		let mut request = PendingRequest {
			id: id.clone(),
			prompt: PromptSet::default(),
			max_age: None,
			acr_values: Vec::new(),
			login_hint: None,
			id_token_hint_sub: None,
			client_id: Some("app-web".to_owned()),
		};
		edit(&mut request);
		self.authorization.add_request(request);
		id
	}

	pub fn delivered(&self, id: &PendingRequestId) -> Vec<AuthenticationOutcome> {
		self.authorization.delivered(id)
	}

	pub fn command(
		&self,
		request: &PendingRequestId,
		identifier: &str,
		password: &str,
		browser: &BrowserId,
		ip: &str,
	) -> LoginCommand {
		LoginCommand {
			request_id: request.clone(),
			identifier: identifier.to_owned(),
			password: SecretText::new(password),
			remember: false,
			close_session: None,
			browser: browser.hash(),
			browser_assigned: false,
			session_cookies: self.cookies(browser),
			context: RequestContext::none()
				.with_ip(SourceIp::new(ip.parse().expect("ip")))
				.with_user_agent("Mozilla/5.0 (X11; Linux)"),
		}
	}

	pub async fn login(
		&self,
		request: &PendingRequestId,
		identifier: &str,
		password: &str,
		browser: &BrowserId,
	) -> Result<LoginOutcome, LoginError> {
		let outcome = self
			.flow
			.login(self.command(request, identifier, password, browser, IP))
			.await;
		if let Ok(LoginOutcome::Authenticated {
			session_cookie,
			slot,
			..
		}) = &outcome
		{
			self.store_cookie(browser, SlotCookie::new(*slot, session_cookie.hash()));
		}
		outcome
	}

	/// What the browser does with a `Set-Cookie` of a session cookie.
	pub fn store_cookie(&self, browser: &BrowserId, cookie: SlotCookie) {
		let mut jar = self.jar.lock().unwrap_or_else(PoisonError::into_inner);
		let held = jar.entry(browser.hash().as_str().to_owned()).or_default();
		held.retain(|old| old.slot != cookie.slot);
		held.push(cookie);
	}

	/// A browser that lost its browser cookie (it now has another id) and kept
	/// its session cookies: `to` sends the session cookies `from` holds.
	pub fn copy_cookies(&self, from: &BrowserId, to: &BrowserId) {
		for cookie in self.cookies(from) {
			self.store_cookie(to, cookie);
		}
	}

	/// The session cookies the browser sends (empty for a fresh browser).
	pub fn cookies(&self, browser: &BrowserId) -> Vec<SlotCookie> {
		self.jar
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.get(browser.hash().as_str())
			.cloned()
			.unwrap_or_default()
	}

	/// Logs `identifier` in successfully and returns the `sid`.
	pub async fn sign_in(
		&self,
		identifier: &str,
		password: &str,
		browser: &BrowserId,
	) -> SessionId {
		let request = self.request(&format!("seed-{}", self.next_request()), "");
		self.login(&request, identifier, password, browser)
			.await
			.expect("login");
		match self.delivered(&request).pop() {
			Some(AuthenticationOutcome::Authenticated(result)) => result.sid,
			other => panic!("no result delivered: {other:?}"),
		}
	}

	/// Stores a valid or expired session of `sub` straight in the storage, as
	/// if it had been created `created_ago` seconds ago and used for the last
	/// time `idle` seconds ago, and gives its cookie to the browser. Returns
	/// the `sid`.
	pub async fn seed_session(
		&self,
		browser: &BrowserId,
		sub: &Subject,
		slot: u8,
		remember: bool,
		created_ago: i64,
		idle: i64,
	) -> SessionId {
		let now = self.now();
		let cookie = SessionCookie::generate().expect("randomness");
		let slot = SessionSlot::new(slot).expect("slot in range");
		let session = Session::restore(RestoredSession {
			sid: SessionId::generate().expect("randomness"),
			cookie_hash: cookie.hash(),
			sub: sub.clone(),
			auth_time: now.plus_secs(-created_ago),
			acr: Acr::Pwd,
			browser: browser.hash(),
			slot,
			remember,
			created_at: now.plus_secs(-created_ago),
			last_seen_at: now.plus_secs(-idle),
			context: RequestContext::none()
				.with_ip(SourceIp::new(IP.parse().expect("ip")))
				.with_user_agent("Mozilla/5.0 (X11; Linux)"),
			closed: None,
		})
		.expect("consistent session");
		let mut tx = self.stores.uow.begin().await.expect("begin");
		tx.sessions().save(&session).await.expect("save");
		tx.commit().await.expect("commit");
		self.store_cookie(browser, SlotCookie::new(slot, cookie.hash()));
		session.sid().clone()
	}

	fn next_request(&self) -> usize {
		static NEXT: AtomicUsize = AtomicUsize::new(0);
		NEXT.fetch_add(1, Ordering::SeqCst)
	}
}

pub fn acr_values(values: &[Acr]) -> Vec<Acr> {
	values.to_vec()
}
