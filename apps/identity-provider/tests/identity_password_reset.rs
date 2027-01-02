//! `FindAccountByEmail` and `SetPassword` of `identity-and-accounts` for the
//! password recovery of `authentication` (FR-038, FR-039, FR-029, FR-082,
//! FR-073, FR-107; BR-010, BR-013, BR-026, BR-033; US-011). Run always against
//! memory and, with `TEST_DATABASE_URL`, against PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD};
use identity_provider::identity_and_accounts::application::ports::{
	AuditEventFilter, LeakedCheckUnavailable, LeakedPasswordCheck, Transaction, UnitOfWork,
};
use identity_provider::identity_and_accounts::application::{
	CredentialsOutcome, SetPasswordOutcome,
};
use identity_provider::identity_and_accounts::domain::{
	AccountAuditEvent, AccountAuditRepository, AccountId, AccountRepository, AccountState,
	AdminRole, AuditActor, BackupCodeRepository, CandidatePassword, Email, EmailChangeRepository,
	PasswordRule, RegistrationAttemptRepository, RequestContext, SecondFactorRepository,
	SecretText, SourceIp, VerificationRepository, VerificationSendRepository,
};
use identity_provider::identity_and_accounts::infrastructure::LocalLeakedPasswords;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxWriter, PendingMessage};
use identity_provider::shared_kernel::DomainError;

const ANA: &str = "ana@yimall.co";
const IP: &str = "203.0.113.7";
const NEW_PASSWORD: &str = "Nueva.Ruta2027";

fn context() -> RequestContext {
	RequestContext::none()
		.with_ip(SourceIp::new(IP.parse::<IpAddr>().unwrap()))
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

async fn seed(h: &Harness, email: &str, state: AccountState) -> AccountId {
	h.seed_credentials(email, PASSWORD, state, AdminRole::NotGranted)
		.await
		.id()
		.clone()
}

/// The `password_reset` events of the audit (the credential checks the tests
/// make to read the result leave their own events, which are not the subject).
async fn audit(h: &Harness) -> Vec<AccountAuditEvent> {
	h.adapters
		.audit_queries
		.search(&AuditEventFilter::default(), 1)
		.await
		.expect("query the audit")
		.events
		.into_iter()
		.filter(|event| event.kind().as_str() == "password_reset")
		.collect()
}

async fn outbox(h: &Harness) -> Vec<PendingMessage> {
	h.adapters
		.outbox
		.pending()
		.await
		.expect("outbox")
		.into_iter()
		.filter(|message| message.message.event_type == "password_reset")
		.collect()
}

async fn set(h: &Harness, sub: &AccountId, password: &str) -> SetPasswordOutcome {
	h.adapters
		.set_password()
		.execute_with_context(sub, &SecretText::new(password), &context())
		.await
		.expect("the storage answers")
}

async fn accepts(h: &Harness, email: &str, password: &str) -> bool {
	matches!(
		h.credentials
			.execute(email, &SecretText::new(password))
			.await
			.expect("verify"),
		CredentialsOutcome::Verified(_)
	)
}

async fn hash_of(h: &Harness, email: &str) -> String {
	h.account(email)
		.await
		.expect("the account exists")
		.password_hash()
		.as_phc()
		.to_owned()
}

/// No `password_reset` was written: neither audit nor outbox.
async fn assert_no_events(h: &Harness) {
	assert!(audit(h).await.is_empty(), "no audit event");
	assert!(outbox(h).await.is_empty(), "no outbox message");
}

struct Failing;

#[async_trait]
impl LeakedPasswordCheck for Failing {
	async fn is_leaked(&self, _: &CandidatePassword) -> Result<bool, LeakedCheckUnavailable> {
		Err(LeakedCheckUnavailable)
	}
}

/// A storage whose audit append or outbox enqueue fails: the change must go
/// with them (BR-033, FR-107).
struct Faulty {
	inner: Arc<dyn UnitOfWork>,
	fail_audit: bool,
	fail_outbox: bool,
}

struct FaultyTx<'a> {
	inner: Box<dyn Transaction + 'a>,
	audit: BrokenAudit,
	outbox: BrokenOutbox,
}

struct BrokenAudit(bool);
struct BrokenOutbox(bool);

#[async_trait]
impl AccountAuditRepository for BrokenAudit {
	async fn append(&mut self, _: &AccountAuditEvent) -> Result<(), DomainError> {
		Err(DomainError::unavailable("the audit cannot be written"))
	}
}

#[async_trait]
impl OutboxWriter for BrokenOutbox {
	async fn enqueue(&mut self, _: NewOutboxMessage) -> Result<EventId, DomainError> {
		Err(DomainError::unavailable("the outbox cannot be written"))
	}
}

#[async_trait]
impl UnitOfWork for Faulty {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		Ok(Box::new(FaultyTx {
			inner: self.inner.begin().await?,
			audit: BrokenAudit(self.fail_audit),
			outbox: BrokenOutbox(self.fail_outbox),
		}))
	}
}

#[async_trait]
impl Transaction for FaultyTx<'_> {
	fn accounts(&mut self) -> &mut dyn AccountRepository {
		self.inner.accounts()
	}
	fn email_changes(&mut self) -> &mut dyn EmailChangeRepository {
		self.inner.email_changes()
	}
	fn verifications(&mut self) -> &mut dyn VerificationRepository {
		self.inner.verifications()
	}
	fn verification_sends(&mut self) -> &mut dyn VerificationSendRepository {
		self.inner.verification_sends()
	}
	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptRepository {
		self.inner.registration_attempts()
	}
	fn second_factors(&mut self) -> &mut dyn SecondFactorRepository {
		self.inner.second_factors()
	}
	fn backup_codes(&mut self) -> &mut dyn BackupCodeRepository {
		self.inner.backup_codes()
	}
	fn audit(&mut self) -> &mut dyn AccountAuditRepository {
		if self.audit.0 {
			&mut self.audit
		} else {
			self.inner.audit()
		}
	}
	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		if self.outbox.0 {
			&mut self.outbox
		} else {
			self.inner.outbox()
		}
	}
	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		self.inner.commit().await
	}
}

mod flows {
	use super::*;

	// FR-038: sub and state of the account of an address, and whether it can
	// recover (only an active one, FR-059)
	pub async fn the_lookup_gives_sub_state_and_whether_it_can_recover(h: Harness) {
		let active = seed(&h, ANA, AccountState::Active).await;
		let deactivated = seed(&h, "desactivada@yimall.co", AccountState::Deactivated).await;
		let leaving = seed(&h, "borrado@yimall.co", AccountState::PendingDeletion).await;
		let lookup = h.adapters.find_account_by_email();
		for (email, sub, state, can_recover) in [
			(ANA, &active, AccountState::Active, true),
			(
				"desactivada@yimall.co",
				&deactivated,
				AccountState::Deactivated,
				false,
			),
			(
				"borrado@yimall.co",
				&leaving,
				AccountState::PendingDeletion,
				false,
			),
		] {
			let found = lookup
				.execute(email)
				.await
				.expect("answers")
				.expect("exists");
			assert_eq!(&found.sub, sub, "{email}");
			assert_eq!(found.state, state, "{email}");
			assert_eq!(found.can_recover, can_recover, "{email}");
		}
	}

	// FR-038: an unknown address does not exist; a pending or deleted account is
	// not a usable account (BR-003) and answers alike
	pub async fn the_lookup_does_not_find_unknown_pending_or_deleted_accounts(h: Harness) {
		seed(&h, "pendiente@yimall.co", AccountState::Pending).await;
		seed(&h, "borrada@yimall.co", AccountState::Deleted).await;
		let lookup = h.adapters.find_account_by_email();
		for email in [
			"nadie@yimall.co",
			"pendiente@yimall.co",
			"borrada@yimall.co",
			"no-es-un-correo",
			"",
		] {
			assert_eq!(lookup.execute(email).await.unwrap(), None, "{email:?}");
		}
	}

	// The address is compared normalized, as identity does everywhere
	pub async fn the_lookup_normalizes_the_address(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let found = h
			.adapters
			.find_account_by_email()
			.execute("  ANA@Yimall.CO ")
			.await
			.unwrap()
			.expect("exists");
		assert_eq!(found.sub, sub);
	}

	// A lookup is a read: it audits and publishes nothing (the SPEC lists no
	// event for it, FR-073)
	pub async fn the_lookup_writes_nothing(h: Harness) {
		seed(&h, ANA, AccountState::Active).await;
		let lookup = h.adapters.find_account_by_email();
		lookup.execute(ANA).await.unwrap();
		lookup.execute("nadie@yimall.co").await.unwrap();
		assert_no_events(&h).await;
	}

	// FR-039: the new password replaces the old one, nothing else changes
	pub async fn a_valid_password_replaces_the_current_one(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let before = h.account(ANA).await.unwrap();
		assert_eq!(
			set(&h, &sub, NEW_PASSWORD).await,
			SetPasswordOutcome::Changed
		);
		assert!(accepts(&h, ANA, NEW_PASSWORD).await);
		assert!(!accepts(&h, ANA, PASSWORD).await, "the old one is gone");
		let after = h.account(ANA).await.unwrap();
		assert_ne!(after.password_hash(), before.password_hash());
		assert!(after.password_hash().as_phc().starts_with("$argon2id$"));
		// the profile, the state and the claim `updated_at` are untouched
		assert_eq!(after.state(), AccountState::Active);
		assert_eq!(after.profile(), before.profile());
		assert_eq!(after.updated_at(), before.updated_at());
		assert_eq!(after.created_at(), before.created_at());
		assert_eq!(after.admin_role(), before.admin_role());
	}

	// FR-073, FR-107, BR-033: the fact, its audit and its event are published
	// together, with the same source id and without secrets
	pub async fn the_change_is_audited_and_published_in_the_same_transaction(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		assert_eq!(
			set(&h, &sub, NEW_PASSWORD).await,
			SetPasswordOutcome::Changed
		);
		let events = audit(&h).await;
		let [event] = events.as_slice() else {
			panic!("exactly one audit event, got {}", events.len());
		};
		assert_eq!(event.kind().as_str(), "password_reset");
		assert_eq!(event.subject(), Some(&sub));
		assert_eq!(
			event.actor(),
			&AuditActor::Context("authentication".to_owned())
		);
		assert_eq!(
			event.ip(),
			Some(SourceIp::new(IP.parse::<IpAddr>().unwrap()))
		);
		assert_eq!(event.occurred_at(), h.adapters.clock.now());
		let published = outbox(&h).await;
		let [message] = published.as_slice() else {
			panic!("exactly one outbox message, got {}", published.len());
		};
		assert_eq!(message.message.event_type, "password_reset");
		assert_eq!(message.message.aggregate_id, sub.as_str());
		assert_eq!(message.message.payload["sub"], sub.as_str());
		assert_eq!(message.message.payload["ip"], IP);
		assert_eq!(
			event.source_event_id(),
			Some(message.message.event_id.as_str())
		);
		let rendered = format!("{events:?}{published:?}");
		for secret in [NEW_PASSWORD, PASSWORD, "argon2id", "$argon2"] {
			assert!(!rendered.contains(secret), "no secret in the trail");
		}
	}

	// FR-029, BR-010: every broken rule is reported; nothing changes, nothing
	// is hashed, nothing is audited
	pub async fn a_password_that_breaks_the_policy_is_refused_with_its_rules(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let hash_before = hash_of(&h, ANA).await;
		let too_long = format!("Ab1#{}", "a".repeat(61));
		for (password, rules) in [
			("Ab1#xyz", vec![PasswordRule::Length]),
			(too_long.as_str(), vec![PasswordRule::Length]),
			("camion#2026", vec![PasswordRule::MissingUppercase]),
			("CAMION#2026", vec![PasswordRule::MissingLowercase]),
			("Camion#ruta", vec![PasswordRule::MissingDigit]),
			("Camion2026", vec![PasswordRule::MissingSymbol]),
			(
				"corta",
				vec![
					PasswordRule::Length,
					PasswordRule::MissingUppercase,
					PasswordRule::MissingDigit,
					PasswordRule::MissingSymbol,
				],
			),
		] {
			match set(&h, &sub, password).await {
				SetPasswordOutcome::PolicyViolation(rejection) => {
					assert_eq!(rejection.rules(), rules.as_slice(), "{password}");
				}
				other => panic!("{password}: expected a policy violation, got {other:?}"),
			}
		}
		assert_eq!(hash_of(&h, ANA).await, hash_before);
		assert!(accepts(&h, ANA, PASSWORD).await);
		assert_eq!(h.hasher.hashes.load(Ordering::SeqCst), 0, "nothing hashed");
		assert_no_events(&h).await;
	}

	// FR-063, FR-082: a leaked password is its own outcome
	pub async fn a_leaked_password_is_refused_as_leaked(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let adapters = h
			.adapters
			.clone()
			.with_leaked_password_check(Arc::new(LocalLeakedPasswords::from_list([NEW_PASSWORD])));
		let outcome = adapters
			.set_password()
			.execute_with_context(&sub, &SecretText::new(NEW_PASSWORD), &context())
			.await
			.expect("answers");
		assert_eq!(outcome, SetPasswordOutcome::LeakedPassword);
		assert!(accepts(&h, ANA, PASSWORD).await, "unchanged");
		assert!(!accepts(&h, ANA, NEW_PASSWORD).await);
		assert_no_events(&h).await;
	}

	// FR-065: if the leaked check cannot answer the change fails closed
	pub async fn an_unavailable_leaked_check_fails_closed(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let adapters = h
			.adapters
			.clone()
			.with_leaked_password_check(Arc::new(Failing));
		let outcome = adapters
			.set_password()
			.execute_with_context(&sub, &SecretText::new(NEW_PASSWORD), &context())
			.await;
		assert!(matches!(outcome, Err(DomainError::Unavailable { .. })));
		assert!(accepts(&h, ANA, PASSWORD).await, "unchanged");
		assert_no_events(&h).await;
	}

	// A hasher that fails is a failure, never a change
	pub async fn a_failing_hasher_changes_nothing(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		h.hasher.fail_hash.store(true, Ordering::SeqCst);
		let outcome = h
			.adapters
			.set_password()
			.execute_with_context(&sub, &SecretText::new(NEW_PASSWORD), &context())
			.await;
		assert!(matches!(outcome, Err(DomainError::Unavailable { .. })));
		h.hasher.fail_hash.store(false, Ordering::SeqCst);
		assert!(accepts(&h, ANA, PASSWORD).await, "unchanged");
		assert_no_events(&h).await;
	}

	// BR-013 of recovery (FR-059): only an active account can have its
	// password set; every other state, and an unknown `sub`, is not eligible
	pub async fn only_an_active_account_is_eligible(h: Harness) {
		let mut subs = Vec::new();
		for (email, state) in [
			("pendiente@yimall.co", AccountState::Pending),
			("desactivada@yimall.co", AccountState::Deactivated),
			("borrado@yimall.co", AccountState::PendingDeletion),
			("borrada@yimall.co", AccountState::Deleted),
		] {
			subs.push((email, seed(&h, email, state).await));
		}
		for (email, sub) in &subs {
			let before = hash_of(&h, email).await;
			assert_eq!(
				set(&h, sub, NEW_PASSWORD).await,
				SetPasswordOutcome::NotEligible,
				"{email}"
			);
			assert_eq!(&hash_of(&h, email).await, &before, "{email} unchanged");
		}
		let stranger = AccountId::generate().unwrap();
		assert_eq!(
			set(&h, &stranger, NEW_PASSWORD).await,
			SetPasswordOutcome::NotEligible
		);
		assert_eq!(h.hasher.hashes.load(Ordering::SeqCst), 0, "nothing hashed");
		assert_no_events(&h).await;
	}

	// Eligibility is decided before the password is judged: an ineligible
	// account never learns anything about the policy
	pub async fn eligibility_comes_before_the_password_check(h: Harness) {
		let sub = seed(&h, "desactivada@yimall.co", AccountState::Deactivated).await;
		assert_eq!(set(&h, &sub, "x").await, SetPasswordOutcome::NotEligible);
	}

	// A password set does not depend on the factors of the account
	pub async fn setting_the_password_keeps_the_factors(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		h.adapters
			.store_email_factor()
			.execute(&sub)
			.await
			.expect("factor");
		assert_eq!(
			set(&h, &sub, NEW_PASSWORD).await,
			SetPasswordOutcome::Changed
		);
		let kinds = h
			.adapters
			.list_second_factors()
			.execute(&sub)
			.await
			.unwrap();
		assert_eq!(kinds.len(), 1, "the factor is still enrolled");
	}

	// Two concurrent changes serialize: one password wins and each change is
	// audited once
	pub async fn concurrent_changes_serialize(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let (first, second) =
			tokio::join!(set(&h, &sub, NEW_PASSWORD), set(&h, &sub, "Otra.Ruta2028"));
		assert_eq!(first, SetPasswordOutcome::Changed);
		assert_eq!(second, SetPasswordOutcome::Changed);
		let first_wins = accepts(&h, ANA, NEW_PASSWORD).await;
		let second_wins = accepts(&h, ANA, "Otra.Ruta2028").await;
		assert!(first_wins ^ second_wins, "exactly one password remains");
		assert!(!accepts(&h, ANA, PASSWORD).await);
		assert_eq!(audit(&h).await.len(), 2);
		assert_eq!(outbox(&h).await.len(), 2);
	}

	// The write takes the lock of the address, like every writer of accounts:
	// while another transaction holds it the change waits, then goes through
	pub async fn the_change_waits_for_the_lock_of_the_address(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let mut holder = h.unit_of_work.begin().await.expect("open");
		holder
			.accounts()
			.lock_email(&Email::parse(ANA).unwrap())
			.await
			.expect("lock");
		let set_password = h.adapters.set_password();
		let secret = SecretText::new(NEW_PASSWORD);
		let ctx = context();
		let attempt = set_password.execute_with_context(&sub, &secret, &ctx);
		tokio::pin!(attempt);
		let early = tokio::time::timeout(std::time::Duration::from_millis(500), &mut attempt).await;
		assert!(early.is_err(), "the change must wait for the lock");
		drop(holder);
		assert_eq!(attempt.await.expect("answers"), SetPasswordOutcome::Changed);
		assert!(accepts(&h, ANA, NEW_PASSWORD).await);
	}

	// The outcome never prints the password
	pub async fn the_outcome_never_prints_the_password(h: Harness) {
		let sub = seed(&h, ANA, AccountState::Active).await;
		let outcome = set(&h, &sub, "camion#2026").await;
		assert!(!format!("{outcome:?}").contains("camion#2026"));
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow())).await;
				}
			)+
		}
	};
}

flow_tests!(
	the_lookup_gives_sub_state_and_whether_it_can_recover,
	the_lookup_does_not_find_unknown_pending_or_deleted_accounts,
	the_lookup_normalizes_the_address,
	the_lookup_writes_nothing,
	a_valid_password_replaces_the_current_one,
	the_change_is_audited_and_published_in_the_same_transaction,
	a_password_that_breaks_the_policy_is_refused_with_its_rules,
	a_leaked_password_is_refused_as_leaked,
	an_unavailable_leaked_check_fails_closed,
	a_failing_hasher_changes_nothing,
	only_an_active_account_is_eligible,
	eligibility_comes_before_the_password_check,
	setting_the_password_keeps_the_factors,
	concurrent_changes_serialize,
	the_change_waits_for_the_lock_of_the_address,
	the_outcome_never_prints_the_password,
);

// BR-033, FR-107: if the storage refuses the commit, neither the new hash nor
// its audit nor its event remain
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_commit_leaves_no_change_no_audit_and_no_event() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	let sub = seed(&h, ANA, AccountState::Active).await;
	let hash_before = hash_of(&h, ANA).await;
	backend.store().fail_next_commit();
	let outcome = h
		.adapters
		.set_password()
		.execute_with_context(&sub, &SecretText::new(NEW_PASSWORD), &context())
		.await;
	assert!(outcome.is_err());
	assert_eq!(hash_of(&h, ANA).await, hash_before);
	assert!(accepts(&h, ANA, PASSWORD).await);
	assert_no_events(&h).await;
}

// The password and its hash never reach `Debug` of the use case result
#[tokio::test(flavor = "multi_thread")]
async fn the_lookup_result_has_no_credentials() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	seed(&h, ANA, AccountState::Active).await;
	let found = h
		.adapters
		.find_account_by_email()
		.execute(ANA)
		.await
		.unwrap();
	let rendered = format!("{found:?}");
	assert!(!rendered.contains("argon2") && !rendered.contains("yimall.co"));
}

// BR-033, FR-107: if the audit or the event cannot be written the password is
// not changed either: the three live or die in one transaction
#[tokio::test(flavor = "multi_thread")]
async fn an_unwritable_audit_or_event_leaves_the_password_unchanged() {
	for (fail_audit, fail_outbox) in [(true, false), (false, true)] {
		let backend = MemoryBackend::new();
		let h = Harness::from_adapters(backend.adapters(), backend.uow());
		let sub = seed(&h, ANA, AccountState::Active).await;
		let hash_before = hash_of(&h, ANA).await;
		let mut adapters = h.adapters.clone();
		adapters.unit_of_work = Arc::new(Faulty {
			inner: backend.uow(),
			fail_audit,
			fail_outbox,
		});
		let outcome = adapters
			.set_password()
			.execute_with_context(&sub, &SecretText::new(NEW_PASSWORD), &context())
			.await;
		assert!(
			matches!(outcome, Err(DomainError::Unavailable { .. })),
			"audit failing: {fail_audit}, outbox failing: {fail_outbox}"
		);
		assert_eq!(hash_of(&h, ANA).await, hash_before);
		assert!(accepts(&h, ANA, PASSWORD).await);
		assert_no_events(&h).await;
	}
}
