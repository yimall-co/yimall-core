//! Factor enrollment during the login (US-005: FR-017, FR-040 to FR-045,
//! BR-001, BR-004, BR-005, BR-008, BR-009, BR-024): the real use cases over
//! memory and, with `TEST_DATABASE_URL`, over PostgreSQL, with a fake
//! `identity-and-accounts` that stores the factors and the backup codes.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::atomic::Ordering;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, ENROLL_CODE, FlowHarness, IP, T0};
use identity_provider::authentication::application::ports::{AuthenticationOutcome, FactorKind};
use identity_provider::authentication::application::{LoginOutcome, StepContext, StepError};
use identity_provider::authentication::domain::{
	Acr, AttemptKey, BrowserId, PendingStep, SecretText, SourceIp,
};
use identity_provider::shared_kernel::Timestamp;

const MIN: i64 = 60;

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					super::$name(FlowHarness::new(backend.stores())).await;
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
					super::$name(FlowHarness::new(backend.stores())).await;
				}
			)+
		}
	};
}

flow_tests!(
	mfa_without_a_factor_asks_to_enroll_and_opens_no_session,
	a_handle_serves_only_its_own_step,
	a_totp_enrollment_shows_the_secret_confirms_and_authenticates_with_mfa,
	a_wrong_totp_confirmation_stores_nothing_and_counts_a_failure,
	confirming_without_starting_a_totp_enrollment_is_refused,
	an_account_with_a_totp_cannot_start_another,
	the_email_factor_is_enrolled_with_a_code_and_authenticates_with_mfa,
	a_wrong_or_expired_enrollment_code_stores_no_factor,
	the_enrollment_code_shares_the_send_limit_and_reports_a_mail_failure,
	the_first_factor_generates_ten_backup_codes_shown_once,
	a_failure_after_the_factor_is_stored_discards_the_handle,
	a_blocked_pair_cannot_confirm_an_enrollment,
	an_enrollment_for_a_full_browser_is_refused_before_it_starts,
	the_secrets_of_an_enrollment_never_reach_a_debug_representation,
);

// --- helpers ---

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn code(raw: &str) -> SecretText {
	SecretText::new(raw)
}

fn next() -> usize {
	use std::sync::atomic::AtomicUsize;
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	NEXT.fetch_add(1, Ordering::SeqCst)
}

/// `ana` (no factor) logs in for a request that asks for `mfa`: the handle of
/// the enrollment.
async fn enrolling(h: &FlowHarness, browser: &BrowserId) -> StepContext {
	let request = h.request_with(&format!("req-{}", next()), |r| {
		r.acr_values = vec![Acr::Mfa]
	});
	let handle = match h.login(&request, ANA, ANA_PASSWORD, browser).await {
		Ok(LoginOutcome::EnrollmentRequired { pending }) => pending,
		other => panic!("expected an enrollment, got {other:?}"),
	};
	h.step(&request, &handle, browser)
}

async fn valid_sessions(h: &FlowHarness, browser: &BrowserId) -> usize {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	let open = tx
		.sessions()
		.open_of_browser(&browser.hash())
		.await
		.expect("sessions");
	open.iter().filter(|s| s.is_valid_at(h.now())).count()
}

async fn failures(h: &FlowHarness) -> usize {
	let key = AttemptKey::of(ANA, SourceIp::new(IP.parse().unwrap()));
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.count_failures_after(&key, at(-1))
		.await
		.expect("count")
}

async fn send_enrollment_code(h: &FlowHarness, ctx: &StepContext) -> Result<(), StepError> {
	h.second_factor
		.send_code(ctx, PendingStep::Enrollment)
		.await
		.map(|_| ())
}

fn wrong_code_for(right: &str) -> String {
	if right == "000000" {
		"000001".to_owned()
	} else {
		"000000".to_owned()
	}
}

// --- FR-017, FR-028, FR-040 ---

// FR-028, BR-004: `mfa` asked and no factor: enroll, no session meanwhile
async fn mfa_without_a_factor_asks_to_enroll_and_opens_no_session(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
	assert!(h.identity.factors_of(ANA).is_empty());
}

// FR-017, BR-024: with a `pwd` session the password is asked again, then the
// enrollment; the session is upgraded in place (FR-047)
async fn a_handle_serves_only_its_own_step(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.advance(MIN);
	let ctx = enrolling(&h, &browser).await;
	// an enrollment handle is not a second-factor handle
	assert_eq!(
		h.second_factor
			.verify(
				&ctx,
				identity_provider::authentication::application::SecondFactorKind::Totp,
				&code("492039")
			)
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(
		h.second_factor
			.send_code(&ctx, PendingStep::SecondFactor)
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	h.second_factor.begin_totp(&ctx).await.unwrap();
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.unwrap();
	let delivered = h.delivered(&ctx.request_id);
	let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("one result");
	};
	assert_eq!(
		(result.sid.clone(), result.acr, result.auth_time),
		(sid, Acr::Mfa, at(MIN)),
		"the session of the account is raised, not duplicated"
	);
	assert_eq!(valid_sessions(&h, &browser).await, 1);
	let view = h
		.stores
		.queries
		.find_valid_by_cookie(&enrolled.completed.session_cookie.hash(), h.now())
		.await
		.unwrap();
	assert!(view.is_some());
	// and a second-factor handle cannot enroll
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let request = h.request("req-second", "");
	let handle = h.password_step(&request, ANA, ANA_PASSWORD, &browser).await;
	let second = h.step(&request, &handle, &browser);
	assert_eq!(
		h.second_factor.begin_totp(&second).await.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&second, FactorKind::Totp, &code(ENROLL_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
}

// --- FR-041, FR-042, FR-044, FR-045 ---

async fn a_totp_enrollment_shows_the_secret_confirms_and_authenticates_with_mfa(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	// FR-041: the secret as text and as the URI of the QR code
	let shown = h.second_factor.begin_totp(&ctx).await.unwrap();
	assert_eq!(shown.secret.expose(), "JBSWY3DPEHPK3PXP");
	assert!(
		shown
			.provisioning_uri
			.expose()
			.starts_with("otpauth://totp/")
	);
	assert!(
		h.identity.factors_of(ANA).is_empty(),
		"not stored until confirmed"
	);
	// FR-042: a valid code stores the factor
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.unwrap();
	assert_eq!(h.identity.factors_of(ANA), [FactorKind::Totp]);
	// FR-045, BR-005: authenticated with mfa
	let view = h
		.stores
		.queries
		.find_valid_by_cookie(&enrolled.completed.session_cookie.hash(), h.now())
		.await
		.unwrap()
		.expect("the cookie opens the session");
	assert_eq!((view.acr, view.auth_time), (Acr::Mfa, h.now()));
	assert_eq!(view.acr.amr_values(), ["pwd", "otp", "mfa"]);
	let delivered = h.delivered(&ctx.request_id);
	let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("one result with a user");
	};
	assert_eq!((result.acr, result.sub.clone()), (Acr::Mfa, h.sub(ANA)));
	assert_eq!(valid_sessions(&h, &browser).await, 1);
	// the handle is single use
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(h.delivered(&ctx.request_id).len(), 1);
}

// FR-042: a code that is not the one of the new secret stores nothing
async fn a_wrong_totp_confirmation_stores_nothing_and_counts_a_failure(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	for presented in ["", "000000", "12345"] {
		assert_eq!(
			h.second_factor
				.confirm_enrollment(&ctx, FactorKind::Totp, &code(presented))
				.await
				.unwrap_err(),
			StepError::InvalidCode,
			"{presented:?}"
		);
	}
	assert!(h.identity.factors_of(ANA).is_empty());
	assert!(!h.identity.backup_generated(ANA));
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
	assert_eq!(failures(&h).await, 3);
	h.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.expect("the right code still confirms");
}

async fn confirming_without_starting_a_totp_enrollment_is_refused(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
			.await
			.unwrap_err(),
		StepError::EnrollmentNotStarted
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert_eq!(failures(&h).await, 0);
}

async fn an_account_with_a_totp_cannot_start_another(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	assert_eq!(
		h.second_factor.begin_totp(&ctx).await.unwrap_err(),
		StepError::AlreadyEnrolled
	);
}

// --- FR-043 ---

async fn the_email_factor_is_enrolled_with_a_code_and_authenticates_with_mfa(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	let sent = h
		.second_factor
		.send_code(&ctx, PendingStep::Enrollment)
		.await
		.unwrap();
	assert_eq!(sent.expires_at, at(10 * MIN), "valid 10 minutes");
	let mailed = h.mail.sent();
	assert_eq!(mailed.len(), 1);
	assert_eq!(mailed[0].recipient.as_str(), ANA);
	let digits = h.last_code(ANA);
	assert!(digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()));
	assert!(
		h.identity.factors_of(ANA).is_empty(),
		"stored only on receipt"
	);
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Email, &code(&digits))
		.await
		.unwrap();
	assert_eq!(h.identity.factors_of(ANA), [FactorKind::Email]);
	let view = h
		.stores
		.queries
		.find_valid_by_cookie(&enrolled.completed.session_cookie.hash(), h.now())
		.await
		.unwrap()
		.expect("the session");
	assert_eq!(view.acr, Acr::Mfa);
	// the code was used up
	let sub = h.sub(ANA);
	let mut tx = h.stores.uow.begin().await.unwrap();
	assert!(tx.email_codes().find(&sub).await.unwrap().is_none());
}

async fn a_wrong_or_expired_enrollment_code_stores_no_factor(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	send_enrollment_code(&h, &ctx).await.unwrap();
	let mailed = h.last_code(ANA);
	let wrong = wrong_code_for(&mailed);
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Email, &code(&wrong))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	assert!(h.identity.factors_of(ANA).is_empty());
	// the wrong attempt counted against the live code
	let sub = h.sub(ANA);
	let mut tx = h.stores.uow.begin().await.unwrap();
	let live = tx.email_codes().find(&sub).await.unwrap().unwrap();
	assert_eq!(live.attempts(), 1);
	drop(tx);
	// a login whose code expired
	h.advance(10 * MIN);
	let second = enrolling(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&second, FactorKind::Email, &code(&mailed))
			.await
			.unwrap_err(),
		StepError::InvalidCode,
		"expired"
	);
	assert!(h.identity.factors_of(ANA).is_empty());
	assert!(!h.identity.backup_generated(ANA));
	assert_eq!(valid_sessions(&h, &browser).await, 0);
}

// FR-032 (enrollment is one of the purposes), FR-039
async fn the_enrollment_code_shares_the_send_limit_and_reports_a_mail_failure(h: FlowHarness) {
	let sub = h.sub(ANA);
	let browser = browser();
	let mut tx = h.stores.uow.begin().await.unwrap();
	tx.email_codes().record_send(&sub, at(0)).await.unwrap();
	tx.email_codes()
		.record_send(&sub, at(4 * MIN))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	h.advance(8 * MIN);
	let ctx = enrolling(&h, &browser).await;
	h.fail_mail.store(true, Ordering::SeqCst);
	assert_eq!(
		send_enrollment_code(&h, &ctx).await.unwrap_err(),
		StepError::CodeNotSent {
			factors: vec![FactorKind::Totp]
		},
		"the failed send still counts as the third"
	);
	h.fail_mail.store(false, Ordering::SeqCst);
	h.advance(2 * MIN);
	let ctx = enrolling(&h, &browser).await;
	assert_eq!(
		send_enrollment_code(&h, &ctx).await.unwrap_err(),
		StepError::SendLimited {
			retry_at: at(15 * MIN),
			retry_after_secs: 300
		}
	);
	assert!(h.mail.sent().is_empty());
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	// the other factor is still there
	h.second_factor
		.begin_totp(&ctx)
		.await
		.expect("TOTP is offered");
}

// FR-044: 10 backup codes, shown once, generated in identity
async fn the_first_factor_generates_ten_backup_codes_shown_once(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	assert!(!h.identity.backup_generated(ANA));
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.unwrap();
	assert_eq!(enrolled.backup_codes.len(), 10);
	let mut unique: Vec<&str> = enrolled.backup_codes.iter().map(|c| c.expose()).collect();
	unique.sort_unstable();
	unique.dedup();
	assert_eq!(unique.len(), 10);
	assert!(h.identity.backup_generated(ANA));
	// shown once: they stay in the answer of the enrollment only. The handle
	// is gone, so no second answer can carry them again
	assert!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
			.await
			.is_err()
	);
}

// The factor is stored but the rest cannot finish: fail closed and make the
// user start again (the account now asks for the factor)
async fn a_failure_after_the_factor_is_stored_discards_the_handle(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	h.identity.fail_backup.store(true, Ordering::SeqCst);
	assert_eq!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
			.await
			.unwrap_err(),
		StepError::Unavailable
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
	assert_eq!(
		h.second_factor.begin_totp(&ctx).await.unwrap_err(),
		StepError::PendingInvalid,
		"the handle is gone"
	);
}

// FR-071
async fn a_blocked_pair_cannot_confirm_an_enrollment(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	for _ in 0..10 {
		let _ = h
			.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code("000000"))
			.await;
	}
	let calls = h.identity.factor_calls();
	assert!(matches!(
		h.second_factor
			.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
			.await,
		Err(StepError::Blocked { .. })
	));
	assert_eq!(h.identity.factor_calls(), calls);
	assert!(h.identity.factors_of(ANA).is_empty());
}

// FR-050: the browser limit is told at the password step, before any code
async fn an_enrollment_for_a_full_browser_is_refused_before_it_starts(h: FlowHarness) {
	use identity_provider::authentication::application::LoginError;
	let browser = browser();
	for n in 0..5 {
		let email = format!("u{n}@yimall.co");
		h.identity
			.add(&email, "Ruta#2026z", harness::FakeState::Active, false);
		h.sign_in(&email, "Ruta#2026z", &browser).await;
	}
	let request = h.request_with("req-full", |r| r.acr_values = vec![Acr::Mfa]);
	assert!(matches!(
		h.login(&request, ANA, ANA_PASSWORD, &browser).await,
		Err(LoginError::SessionLimitReached { .. })
	));
	assert_eq!(h.identity.factor_calls(), 0);
}

// NFR-007
async fn the_secrets_of_an_enrollment_never_reach_a_debug_representation(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	let shown = h.second_factor.begin_totp(&ctx).await.unwrap();
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.unwrap();
	let printed = format!("{shown:?} {enrolled:?} {ctx:?}");
	for secret in [
		shown.secret.expose(),
		shown.provisioning_uri.expose(),
		enrolled.backup_codes[0].expose(),
		enrolled.completed.session_cookie.expose(),
		ctx.handle.expose(),
	] {
		assert!(!printed.contains(secret), "{printed}");
	}
}
