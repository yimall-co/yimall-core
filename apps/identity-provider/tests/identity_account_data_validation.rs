//! US-004: validación de perfil y contraseña (FR-014, FR-015, FR-029,
//! FR-082) con los adaptadores reales en memoria, reloj manual y la lista
//! local de contraseñas filtradas.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use identity_provider::identity_and_accounts::application::PasswordValidationError;
use identity_provider::identity_and_accounts::application::ports::{
	LeakedCheckUnavailable, LeakedPasswordCheck, PasswordHasher,
};
use identity_provider::identity_and_accounts::domain::{
	CandidatePassword, FieldRule, PasswordRule, ProfileField, RawProfile,
};
use identity_provider::identity_and_accounts::infrastructure::memory::ManualClock;
use identity_provider::identity_and_accounts::infrastructure::{
	IdentityAdapters, LocalLeakedPasswords,
};
use identity_provider::shared_kernel::Timestamp;

/// 2026-12-02T00:00:00Z: «hoy es 2026-12-02» de los antecedentes de US-004.
const TODAY: i64 = 1_796_169_600;

fn adapters() -> IdentityAdapters {
	IdentityAdapters::in_memory().with_clock(Arc::new(ManualClock::new(
		Timestamp::from_epoch_secs(TODAY),
	)))
}

fn valid_profile() -> RawProfile {
	RawProfile {
		email: "ana@yimall.co".into(),
		given_name: "Ana".into(),
		family_name: "Gómez".into(),
		birth_date: "2008-12-02".into(),
		alias: Some("ana.gomez".into()),
		phone: Some("+573001234567".into()),
	}
}

fn invalid_field(mutate: impl FnOnce(&mut RawProfile)) -> Vec<(ProfileField, FieldRule)> {
	let mut raw = valid_profile();
	mutate(&mut raw);
	adapters()
		.validate_account_data()
		.validate_profile(&raw)
		.expect_err("debía rechazarse")
		.issues()
		.iter()
		.map(|issue| (issue.field, issue.rule))
		.collect()
}

// US-004, FR-014: «Datos inválidos»
#[test]
fn each_invalid_value_of_the_acceptance_table_is_rejected_by_its_field() {
	assert_eq!(
		invalid_field(|p| p.given_name = String::new()),
		[(ProfileField::GivenName, FieldRule::Required)]
	);
	assert_eq!(
		invalid_field(|p| p.family_name = "a".repeat(101)),
		[(ProfileField::FamilyName, FieldRule::TooLong)]
	);
	assert_eq!(
		invalid_field(|p| p.email = "ana.yimall.co".into()),
		[(ProfileField::Email, FieldRule::InvalidFormat)]
	);
	assert_eq!(
		invalid_field(|p| p.email = format!("{}@yimall.co", "a".repeat(245))),
		[(ProfileField::Email, FieldRule::TooLong)]
	);
	assert_eq!(
		invalid_field(|p| p.phone = Some("3001234567".into())),
		[(ProfileField::Phone, FieldRule::InvalidFormat)]
	);
	assert_eq!(
		invalid_field(|p| p.alias = Some("ab".into())),
		[(ProfileField::Alias, FieldRule::TooShort)]
	);
	assert_eq!(
		invalid_field(|p| p.alias = Some("ana gomez".into())),
		[(ProfileField::Alias, FieldRule::InvalidFormat)]
	);
}

// FR-015, BR-008: «Edad mínima» con hoy = 2026-12-02 según el reloj
#[test]
fn the_minimum_age_is_evaluated_against_the_clock() {
	let validation = adapters().validate_account_data();
	let mut raw = valid_profile();
	raw.birth_date = "2008-12-02".into();
	assert!(validation.validate_profile(&raw).is_ok());
	raw.birth_date = "2008-12-03".into();
	let error = validation.validate_profile(&raw).unwrap_err();
	assert_eq!(error.issues()[0].rule, FieldRule::Underage);
}

// FR-014, BR-016: «Teléfono repetido» se acepta
#[test]
fn a_repeated_phone_is_accepted() {
	let validation = adapters().validate_account_data();
	assert!(validation.validate_profile(&valid_profile()).is_ok());
	assert!(validation.validate_profile(&valid_profile()).is_ok());
}

async fn rules_of(raw: &str) -> Vec<PasswordRule> {
	match adapters()
		.validate_account_data()
		.validate_password(raw)
		.await
		.expect_err("debía rechazarse")
	{
		PasswordValidationError::Rejected(rejection) => rejection.rules().to_vec(),
		other => panic!("error inesperado: {other:?}"),
	}
}

// US-004, FR-029: «Contraseña que incumple la política»
#[tokio::test]
async fn policy_violations_report_the_broken_rule() {
	assert_eq!(rules_of("Ab#1").await, [PasswordRule::Length]);
	assert_eq!(
		rules_of("camion#2026").await,
		[PasswordRule::MissingUppercase]
	);
	assert_eq!(rules_of("Camion2026").await, [PasswordRule::MissingSymbol]);
}

// US-004: «Contraseña filtrada» (la lista local embebida la incluye)
#[tokio::test]
async fn a_leaked_password_is_rejected_as_leaked() {
	assert_eq!(rules_of("Camion#2026").await, [PasswordRule::Leaked]);
}

// FR-082: con una lista local inyectada, una contraseña de ella se rechaza
#[tokio::test]
async fn an_injected_local_list_decides_which_passwords_are_leaked() {
	let adapters = adapters()
		.with_leaked_password_check(Arc::new(LocalLeakedPasswords::from_list(["Zeta#Unica9"])));
	let validation = adapters.validate_account_data();
	assert!(matches!(
		validation.validate_password("Zeta#Unica9").await,
		Err(PasswordValidationError::Rejected(rejection)) if rejection.has(PasswordRule::Leaked)
	));
	// «Camion#2026» ya no está en la lista inyectada
	assert!(validation.validate_password("Camion#2026").await.is_ok());
}

struct CountingCheck {
	calls: AtomicUsize,
	answer: Result<bool, LeakedCheckUnavailable>,
}

#[async_trait]
impl LeakedPasswordCheck for CountingCheck {
	async fn is_leaked(&self, _: &CandidatePassword) -> Result<bool, LeakedCheckUnavailable> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		self.answer
	}
}

// La comprobación de filtradas solo se consulta si la política se cumple
#[tokio::test]
async fn the_leaked_check_is_not_consulted_for_passwords_that_already_fail_the_policy() {
	let check = Arc::new(CountingCheck {
		calls: AtomicUsize::new(0),
		answer: Ok(false),
	});
	let adapters = adapters().with_leaked_password_check(check.clone());
	let validation = adapters.validate_account_data();
	assert!(validation.validate_password("Ab#1").await.is_err());
	assert_eq!(check.calls.load(Ordering::SeqCst), 0);
	assert!(validation.validate_password("Camion#2030").await.is_ok());
	assert_eq!(check.calls.load(Ordering::SeqCst), 1);
}

// Falla cerrado: sin respuesta de la comprobación no se acepta la contraseña
#[tokio::test]
async fn an_unavailable_leaked_check_fails_closed() {
	let check = Arc::new(CountingCheck {
		calls: AtomicUsize::new(0),
		answer: Err(LeakedCheckUnavailable),
	});
	let adapters = adapters().with_leaked_password_check(check);
	assert_eq!(
		adapters
			.validate_account_data()
			.validate_password("Camion#2030")
			.await
			.unwrap_err(),
		PasswordValidationError::CheckUnavailable
	);
}

// BR-026: una contraseña aceptada se guarda como hash Argon2id y se verifica
#[tokio::test]
async fn an_accepted_password_hashes_and_verifies_with_the_default_hasher() {
	let adapters = adapters();
	let password = adapters
		.validate_account_data()
		.validate_password("Camion#2030")
		.await
		.unwrap();
	let hasher: &dyn PasswordHasher = adapters.password_hasher.as_ref();
	let hash = hasher.hash(&password).await.unwrap();
	assert!(hash.as_phc().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
	assert_eq!(hasher.verify(&password, &hash).await, Ok(true));
	assert!(!hasher.needs_rehash(&hash));
}
