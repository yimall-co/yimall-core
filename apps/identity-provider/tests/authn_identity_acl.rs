//! `IdentityAccountsAcl` end to end against a **real** `identity-and-accounts`
//! (BR-001, FR-023, FR-024, FR-025, FR-089): real `VerifyCredentials`,
//! `ListSecondFactors` and `AccountQuery` over memory and, with
//! `TEST_DATABASE_URL`, over PostgreSQL. The password recovery ACL
//! (`IdentityRecoveryAcl`: `FindAccountByEmail` and `SetPassword`, FR-038,
//! FR-039, FR-059, FR-062, FR-063, FR-066) is proved the same way. The login suites use a fake identity;
//! this one proves the translation (credentials, account standing, factors,
//! unavailable) with the real context behind the ACL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend};
use harness::{FastHasher, Harness, OTHER_PASSWORD, PASSWORD};
use identity_provider::authentication::application::ports::{
	AccountDirectory, AccountStanding, DirectoryUnavailable, PasswordVerification, PasswordVerifier,
};
use identity_provider::authentication::application::ports::{
	CodeVerdict, FactorKind, FactorsError, PasswordChange, PasswordPolicyRule, PasswordSetter,
	RecoveryDirectory, RecoveryLookup, SecondFactorGateway,
};
use identity_provider::authentication::domain::{RequestContext, SecretText, SourceIp, Subject};
use identity_provider::authentication::infrastructure::{
	IdentityAccountsAcl, IdentityFactorUseCases, IdentityRecoveryAcl, IdentitySecondFactorsAcl,
};
use identity_provider::identity_and_accounts::application::VerifyCredentials;
use identity_provider::identity_and_accounts::application::ports::{
	AccountQuery, AccountView, AuditEventFilter, LeakedCheckUnavailable, LeakedPasswordCheck,
	Transaction, UnitOfWork,
};
use identity_provider::identity_and_accounts::application::{
	FindAccountByEmail, SetPassword, ValidateAccountData,
};
use identity_provider::identity_and_accounts::domain::CandidatePassword;
use identity_provider::identity_and_accounts::domain::{
	Account, AccountId, AccountState, AdminRole,
};
use identity_provider::identity_and_accounts::infrastructure::LocalLeakedPasswords;
use identity_provider::shared_kernel::DomainError;

const ANA: &str = "ana@yimall.co";

fn acl(h: &Harness, accounts: Arc<dyn AccountQuery>) -> IdentityAccountsAcl {
	IdentityAccountsAcl::new(
		h.credentials.clone(),
		h.adapters.list_second_factors(),
		accounts,
	)
}

fn context() -> RequestContext {
	RequestContext::none()
		.with_ip(SourceIp::new("203.0.113.5".parse::<IpAddr>().unwrap()))
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

async fn verify(
	acl: &IdentityAccountsAcl,
	identifier: &str,
	password: &str,
) -> PasswordVerification {
	acl.verify(identifier, &SecretText::new(password), &context())
		.await
}

fn sub_of(account: &Account) -> Subject {
	Subject::restore(account.id().as_str()).expect("identity subs are UUID v4")
}

async fn seed(h: &Harness, email: &str, state: AccountState) -> Account {
	h.seed_credentials(email, PASSWORD, state, AdminRole::NotGranted)
		.await
}

fn gateway(h: &Harness) -> IdentitySecondFactorsAcl {
	IdentitySecondFactorsAcl::new(IdentityFactorUseCases {
		list: h.adapters.list_second_factors(),
		verify_totp: h.adapters.verify_totp(),
		use_backup_code: h.adapters.use_backup_code(),
		enroll_totp: h.adapters.enroll_totp(),
		confirm_totp: h.adapters.confirm_totp(),
		store_email: h.adapters.store_email_factor(),
		generate_backup_codes: h.adapters.generate_backup_codes(),
	})
}

fn recovery(h: &Harness) -> IdentityRecoveryAcl {
	IdentityRecoveryAcl::new(
		h.adapters.find_account_by_email(),
		h.adapters.set_password(),
	)
}

const NEW_PASSWORD: &str = "Nueva.Ruta2027";

async fn set_password(acl: &IdentityRecoveryAcl, sub: &Subject, password: &str) -> PasswordChange {
	acl.set(sub, &SecretText::new(password), &context()).await
}

/// A leaked-password check that cannot answer.
struct BrokenLeakedCheck;

#[async_trait]
impl LeakedPasswordCheck for BrokenLeakedCheck {
	async fn is_leaked(&self, _: &CandidatePassword) -> Result<bool, LeakedCheckUnavailable> {
		Err(LeakedCheckUnavailable)
	}
}

mod flows {
	use super::*;

	// FR-035 to FR-037, FR-043, FR-044: the real factors through the gateway;
	// `Accepted` and `Rejected` keep their meaning end to end
	pub async fn the_second_factor_gateway_translates_the_real_answers(
		h: Harness,
		_queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let sub = sub_of(&account);
		let gateway = gateway(&h);
		let ctx = context();
		assert_eq!(gateway.enrolled(&sub).await, Ok(vec![]));
		// the email factor and the backup codes (10, shown once)
		gateway.store_email_factor(&sub, &ctx).await.unwrap();
		assert_eq!(gateway.enrolled(&sub).await, Ok(vec![FactorKind::Email]));
		let codes = gateway.generate_backup_codes(&sub, &ctx).await.unwrap();
		assert_eq!(codes.len(), 10);
		let (good, other) = (&codes[0], &codes[1]);
		// a backup code serves once; a wrong one never
		assert_eq!(
			gateway
				.use_backup_code(&sub, &SecretText::new("no-es-un-codigo"), &ctx)
				.await,
			Ok(CodeVerdict::Rejected)
		);
		assert_eq!(
			gateway.use_backup_code(&sub, good, &ctx).await,
			Ok(CodeVerdict::Accepted)
		);
		assert_eq!(
			gateway.use_backup_code(&sub, good, &ctx).await,
			Ok(CodeVerdict::Rejected),
			"used"
		);
		assert_eq!(
			gateway.use_backup_code(&sub, other, &ctx).await,
			Ok(CodeVerdict::Accepted)
		);
		// without a TOTP factor any TOTP code is rejected
		assert_eq!(
			gateway
				.verify_totp(&sub, &SecretText::new("123456"), &ctx)
				.await,
			Ok(CodeVerdict::Rejected)
		);
		// a confirmation without a started enrollment
		assert_eq!(
			gateway
				.confirm_totp(&sub, &SecretText::new("123456"), &ctx)
				.await,
			Err(FactorsError::NoPendingEnrollment)
		);
	}

	// An account that cannot authenticate does not enroll nor verify
	pub async fn the_second_factor_gateway_refuses_an_inactive_account(
		h: Harness,
		_queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Deactivated).await;
		let sub = sub_of(&account);
		let gateway = gateway(&h);
		let ctx = context();
		assert_eq!(
			gateway.store_email_factor(&sub, &ctx).await,
			Err(FactorsError::AccountNotActive)
		);
		assert!(matches!(
			gateway.generate_backup_codes(&sub, &ctx).await,
			Err(FactorsError::AccountNotActive)
		));
	}

	// FR-023: the real credential check, through the ACL, gives the `sub`
	pub async fn verified_credentials_give_the_sub_of_an_active_account(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let acl = acl(&h, queries);
		let expected = PasswordVerification::Verified {
			sub: sub_of(&account),
			standing: AccountStanding::Active,
		};
		assert_eq!(verify(&acl, ANA, PASSWORD).await, expected);
		// the address is compared without regard to case or surrounding spaces
		assert_eq!(verify(&acl, " ANA@yimall.co ", PASSWORD).await, expected);
	}

	// FR-024, BR-003: every negative answer is the same rejection
	pub async fn a_wrong_password_or_a_missing_or_unusable_account_is_rejected(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		seed(&h, ANA, AccountState::Active).await;
		seed(&h, "pendiente@yimall.co", AccountState::Pending).await;
		seed(&h, "borrada@yimall.co", AccountState::Deleted).await;
		let acl = acl(&h, queries);
		for (identifier, password, what) in [
			(ANA, OTHER_PASSWORD, "wrong password"),
			("nadie@yimall.co", PASSWORD, "unknown account"),
			("pendiente@yimall.co", PASSWORD, "pending account"),
			("borrada@yimall.co", PASSWORD, "deleted account"),
			("no-es-un-correo", PASSWORD, "not an address"),
			("", "", "nothing"),
			(ANA, "", "empty password"),
		] {
			assert_eq!(
				verify(&acl, identifier, password).await,
				PasswordVerification::Rejected,
				"{what}"
			);
		}
	}

	// FR-025: a deactivated or pending-deletion account is told apart from a
	// wrong password; only an active one is `Active`
	pub async fn a_deactivated_or_pending_deletion_account_is_verified_as_inactive(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let deactivated = seed(&h, "desactivada@yimall.co", AccountState::Deactivated).await;
		let leaving = seed(&h, "borrado@yimall.co", AccountState::PendingDeletion).await;
		let active = seed(&h, ANA, AccountState::Active).await;
		let acl = acl(&h, queries);
		for (email, account, standing) in [
			(
				"desactivada@yimall.co",
				&deactivated,
				AccountStanding::Inactive,
			),
			("borrado@yimall.co", &leaving, AccountStanding::Inactive),
			(ANA, &active, AccountStanding::Active),
		] {
			assert_eq!(
				verify(&acl, email, PASSWORD).await,
				PasswordVerification::Verified {
					sub: sub_of(account),
					standing
				},
				"{email}"
			);
		}
		// the wrong password of an inactive account is still a plain rejection
		assert_eq!(
			verify(&acl, "desactivada@yimall.co", OTHER_PASSWORD).await,
			PasswordVerification::Rejected
		);
	}

	// FR-010, FR-016: the directory shows the address and the standing, and
	// hides accounts that are pending, deleted or unknown
	pub async fn the_directory_translates_the_account_and_hides_unusable_ones(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let active = seed(&h, ANA, AccountState::Active).await;
		let deactivated = seed(&h, "desactivada@yimall.co", AccountState::Deactivated).await;
		let leaving = seed(&h, "borrado@yimall.co", AccountState::PendingDeletion).await;
		let pending = seed(&h, "pendiente@yimall.co", AccountState::Pending).await;
		let deleted = seed(&h, "borrada@yimall.co", AccountState::Deleted).await;
		let acl = acl(&h, queries);

		for (account, email, standing) in [
			(&active, ANA, AccountStanding::Active),
			(
				&deactivated,
				"desactivada@yimall.co",
				AccountStanding::Inactive,
			),
			(&leaving, "borrado@yimall.co", AccountStanding::Inactive),
		] {
			let found = acl
				.find(&sub_of(account))
				.await
				.expect("the directory answers")
				.expect("a usable account is found");
			assert_eq!(found.sub, sub_of(account));
			assert_eq!(found.email.as_str(), email);
			assert_eq!(found.standing, standing, "{email}");
		}
		for account in [&pending, &deleted] {
			assert_eq!(acl.find(&sub_of(account)).await, Ok(None));
		}
		let stranger = Subject::restore(AccountId::generate().unwrap().as_str()).unwrap();
		assert_eq!(acl.find(&stranger).await, Ok(None));
	}

	// FR-027, BR-004: «has a second factor» is the real list of active factors
	pub async fn the_factor_listing_tells_whether_the_account_has_a_second_factor(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let other = seed(&h, "otra@yimall.co", AccountState::Active).await;
		let acl = acl(&h, queries);
		assert_eq!(acl.has_second_factor(&sub_of(&account)).await, Ok(false));

		h.adapters
			.store_email_factor()
			.execute(account.id())
			.await
			.expect("enroll the email factor");
		assert_eq!(acl.has_second_factor(&sub_of(&account)).await, Ok(true));
		assert_eq!(
			acl.has_second_factor(&sub_of(&other)).await,
			Ok(false),
			"the factors of one account are not the factors of another"
		);
		// an account that does not exist has none
		let stranger = Subject::restore(AccountId::generate().unwrap().as_str()).unwrap();
		assert_eq!(acl.has_second_factor(&stranger).await, Ok(false));
	}

	// FR-038, FR-059: an active account is found with its `sub`; the address
	// is compared normalized
	pub async fn the_recovery_lookup_finds_an_active_account(
		h: Harness,
		_queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let acl = recovery(&h);
		let expected = RecoveryLookup::Recoverable {
			sub: sub_of(&account),
		};
		assert_eq!(acl.find(ANA).await, expected);
		assert_eq!(acl.find("  ANA@Yimall.co ").await, expected);
	}

	// FR-059, BR-012: whoever cannot recover looks the same, whatever the
	// reason (unknown, malformed, pending, deleted, deactivated, leaving)
	pub async fn the_recovery_lookup_does_not_tell_unrecoverable_accounts_apart(
		h: Harness,
		_queries: Arc<dyn AccountQuery>,
	) {
		seed(&h, "pendiente@yimall.co", AccountState::Pending).await;
		seed(&h, "borrada@yimall.co", AccountState::Deleted).await;
		seed(&h, "desactivada@yimall.co", AccountState::Deactivated).await;
		seed(&h, "borrado@yimall.co", AccountState::PendingDeletion).await;
		let acl = recovery(&h);
		for identifier in [
			"nadie@yimall.co",
			"no-es-un-correo",
			"",
			"pendiente@yimall.co",
			"borrada@yimall.co",
			"desactivada@yimall.co",
			"borrado@yimall.co",
		] {
			assert_eq!(
				acl.find(identifier).await,
				RecoveryLookup::NotRecoverable,
				"{identifier:?}"
			);
		}
	}

	// FR-039, FR-066: the new password replaces the old one in the real
	// context, which audits and publishes it (decision 5); the IP and the
	// user agent travel with it
	pub async fn a_valid_password_is_set_and_audited_by_identity(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let acl = recovery(&h);
		assert_eq!(
			set_password(&acl, &sub_of(&account), NEW_PASSWORD).await,
			PasswordChange::Changed
		);
		let verifier = self::acl(&h, queries);
		assert!(matches!(
			verify(&verifier, ANA, NEW_PASSWORD).await,
			PasswordVerification::Verified { .. }
		));
		assert_eq!(
			verify(&verifier, ANA, PASSWORD).await,
			PasswordVerification::Rejected,
			"the old password is gone"
		);
		let events: Vec<_> = h
			.adapters
			.audit_queries
			.search(&AuditEventFilter::default(), 1)
			.await
			.expect("audit")
			.events
			.into_iter()
			.filter(|e| e.kind().as_str() == "password_reset")
			.collect();
		let [event] = events.as_slice() else {
			panic!("one password_reset event, got {}", events.len());
		};
		assert_eq!(event.subject(), Some(account.id()));
		assert_eq!(
			event.ip().map(|ip| ip.to_string()).as_deref(),
			Some("203.0.113.5")
		);
		assert_eq!(
			event.user_agent().map(|ua| ua.as_str()),
			Some("Mozilla/5.0 (X11; Linux)")
		);
	}

	// FR-062: the broken rules come back in the own vocabulary, all of them
	pub async fn a_password_against_the_policy_lists_its_rules(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let sub = sub_of(&account);
		let acl = recovery(&h);
		for (password, rules) in [
			("Ab1#xyz", vec![PasswordPolicyRule::Length]),
			("camion#2026", vec![PasswordPolicyRule::MissingUppercase]),
			("CAMION#2026", vec![PasswordPolicyRule::MissingLowercase]),
			("Camion#ruta", vec![PasswordPolicyRule::MissingDigit]),
			("Camion2026", vec![PasswordPolicyRule::MissingSymbol]),
			(
				"corta",
				vec![
					PasswordPolicyRule::Length,
					PasswordPolicyRule::MissingUppercase,
					PasswordPolicyRule::MissingDigit,
					PasswordPolicyRule::MissingSymbol,
				],
			),
		] {
			assert_eq!(
				set_password(&acl, &sub, password).await,
				PasswordChange::PolicyViolation(rules),
				"{password}"
			);
		}
		// nothing changed
		assert!(matches!(
			verify(&self::acl(&h, queries), ANA, PASSWORD).await,
			PasswordVerification::Verified { .. }
		));
	}

	// FR-063: a leaked password is its own answer, not a policy violation
	pub async fn a_leaked_password_is_refused_as_leaked(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let adapters = h
			.adapters
			.clone()
			.with_leaked_password_check(Arc::new(LocalLeakedPasswords::from_list([NEW_PASSWORD])));
		let acl =
			IdentityRecoveryAcl::new(adapters.find_account_by_email(), adapters.set_password());
		assert_eq!(
			set_password(&acl, &sub_of(&account), NEW_PASSWORD).await,
			PasswordChange::LeakedPassword
		);
		assert!(matches!(
			verify(&self::acl(&h, queries), ANA, PASSWORD).await,
			PasswordVerification::Verified { .. }
		));
	}

	// FR-065: a leaked check that cannot answer is `Unavailable`, never a
	// change nor a rejection of the password
	pub async fn a_leaked_check_that_fails_is_unavailable(
		h: Harness,
		queries: Arc<dyn AccountQuery>,
	) {
		let account = seed(&h, ANA, AccountState::Active).await;
		let adapters = h
			.adapters
			.clone()
			.with_leaked_password_check(Arc::new(BrokenLeakedCheck));
		let acl =
			IdentityRecoveryAcl::new(adapters.find_account_by_email(), adapters.set_password());
		assert_eq!(
			set_password(&acl, &sub_of(&account), NEW_PASSWORD).await,
			PasswordChange::Unavailable
		);
		assert!(matches!(
			verify(&self::acl(&h, queries), ANA, PASSWORD).await,
			PasswordVerification::Verified { .. }
		));
	}

	// FR-059: only an active account can have its password set; any other
	// state, or an unknown `sub`, is the same answer
	pub async fn an_account_that_cannot_recover_is_not_eligible(
		h: Harness,
		_queries: Arc<dyn AccountQuery>,
	) {
		let acl = recovery(&h);
		for (email, state) in [
			("pendiente@yimall.co", AccountState::Pending),
			("desactivada@yimall.co", AccountState::Deactivated),
			("borrado@yimall.co", AccountState::PendingDeletion),
			("borrada@yimall.co", AccountState::Deleted),
		] {
			let account = seed(&h, email, state).await;
			assert_eq!(
				set_password(&acl, &sub_of(&account), NEW_PASSWORD).await,
				PasswordChange::AccountNotEligible,
				"{email}"
			);
		}
		let stranger = Subject::restore(AccountId::generate().unwrap().as_str()).unwrap();
		assert_eq!(
			set_password(&acl, &stranger, NEW_PASSWORD).await,
			PasswordChange::AccountNotEligible
		);
	}
}

macro_rules! acl_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					let queries = backend.queries().0;
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow()), queries).await;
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
					let queries = backend.queries().0;
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow()), queries).await;
				}
			)+
		}
	};
}

acl_tests!(
	verified_credentials_give_the_sub_of_an_active_account,
	a_wrong_password_or_a_missing_or_unusable_account_is_rejected,
	a_deactivated_or_pending_deletion_account_is_verified_as_inactive,
	the_directory_translates_the_account_and_hides_unusable_ones,
	the_factor_listing_tells_whether_the_account_has_a_second_factor,
	the_second_factor_gateway_translates_the_real_answers,
	the_second_factor_gateway_refuses_an_inactive_account,
	the_recovery_lookup_finds_an_active_account,
	the_recovery_lookup_does_not_tell_unrecoverable_accounts_apart,
	a_valid_password_is_set_and_audited_by_identity,
	a_password_against_the_policy_lists_its_rules,
	a_leaked_password_is_refused_as_leaked,
	a_leaked_check_that_fails_is_unavailable,
	an_account_that_cannot_recover_is_not_eligible,
);

// --- FR-089: the storage of identity is down ---

/// A storage that never opens a transaction nor answers a query.
struct Down;

#[async_trait]
impl UnitOfWork for Down {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		Err(DomainError::unavailable("identity storage is down"))
	}
}

#[async_trait]
impl AccountQuery for Down {
	async fn find_by_sub(&self, _: &AccountId) -> Result<Option<AccountView>, DomainError> {
		Err(DomainError::unavailable("identity storage is down"))
	}
}

// FR-089: a failure of the real context is `Unavailable`, never a rejection
// (a rejection would count as a failed attempt)
#[tokio::test(flavor = "multi_thread")]
async fn a_failing_identity_is_unavailable_and_never_a_rejection() {
	let backend = MemoryBackend::new();
	let h = Harness::with_queries(backend.uow(), backend.queries());
	let account = seed(&h, ANA, AccountState::Active).await;
	let down: Arc<Down> = Arc::new(Down);
	let broken = IdentityAccountsAcl::new(
		VerifyCredentials::new(
			Arc::new(FastHasher::default()),
			Arc::clone(&down) as Arc<dyn UnitOfWork>,
			h.clock.clone(),
		),
		identity_provider::identity_and_accounts::application::ListSecondFactors::new(Arc::clone(
			&down,
		)
			as Arc<dyn UnitOfWork>),
		down,
	);
	let sub = sub_of(&account);
	assert_eq!(
		verify(&broken, ANA, PASSWORD).await,
		PasswordVerification::Unavailable
	);
	assert_eq!(broken.find(&sub).await, Err(DirectoryUnavailable));
	assert_eq!(
		broken.has_second_factor(&sub).await,
		Err(DirectoryUnavailable)
	);
	// and the same account answers normally through a working identity
	let working = acl(&h, backend.queries().0);
	assert!(matches!(
		verify(&working, ANA, PASSWORD).await,
		PasswordVerification::Verified { .. }
	));
}

// FR-089: a failing identity is `Unavailable` for the recovery too, never
// «not recoverable» (that would send nothing and tell nothing) nor «not
// eligible»
#[tokio::test(flavor = "multi_thread")]
async fn a_failing_identity_is_unavailable_for_the_recovery() {
	let backend = MemoryBackend::new();
	let h = Harness::with_queries(backend.uow(), backend.queries());
	let account = seed(&h, ANA, AccountState::Active).await;
	let down: Arc<dyn UnitOfWork> = Arc::new(Down);
	let validation =
		ValidateAccountData::new(h.clock.clone(), Arc::new(LocalLeakedPasswords::embedded()));
	let broken = IdentityRecoveryAcl::new(
		FindAccountByEmail::new(Arc::clone(&down)),
		SetPassword::new(
			h.clock.clone(),
			Arc::new(FastHasher::default()),
			validation,
			down,
		),
	);
	assert_eq!(broken.find(ANA).await, RecoveryLookup::Unavailable);
	assert_eq!(
		set_password(&broken, &sub_of(&account), NEW_PASSWORD).await,
		PasswordChange::Unavailable
	);
	// the same account answers normally through a working identity
	let working = recovery(&h);
	assert!(matches!(
		working.find(ANA).await,
		RecoveryLookup::Recoverable { .. }
	));
}
