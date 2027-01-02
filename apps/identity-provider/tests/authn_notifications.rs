//! Security notices by email (US-011: FR-072, FR-073, FR-075, FR-076, BR-016,
//! BR-017): the real use cases over memory and, with `TEST_DATABASE_URL`, over
//! PostgreSQL, with a manual clock, the provisional in-memory `authorization`
//! and a fake `identity-and-accounts`. The notice of a code is not here (it is
//! a code, not a notice): see the second-factor and recovery suites.
//!
//! What the SPEC leaves open is in the feature document: the content of a
//! notice (only its kind goes to the sender), who records a failed send in the
//! audit (T-07) and the destination of the lockout notice.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, ENROLL_CODE, FakeState, FlowHarness, IP, LUIS, TOTP_CODE};
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, FactorKind, PendingRequestId, SecurityNotice,
};
use identity_provider::authentication::application::{
	CodeCommand, LoginError, LoginOutcome, PasswordCommand, RecoveryRequest, SecondFactorKind,
	StepContext,
};
use identity_provider::authentication::domain::{
	Acr, BrowserId, PendingStep, RequestContext, SecretText, SourceIp,
};

const DAY: i64 = 86_400;
const EVA: &str = "eva@yimall.co";
const EVA_PASSWORD: &str = "Ruta#2026x";

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					super::$name(FlowHarness::noticing(backend.stores())).await;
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
					super::$name(FlowHarness::noticing(backend.stores())).await;
				}
			)+
		}
	};
}

flow_tests!(
	a_login_from_a_new_browser_notices_the_account,
	a_browser_is_known_for_ninety_days_from_the_last_authentication_with_credentials,
	the_notice_goes_to_the_address_of_the_account_not_to_what_was_typed,
	a_second_factor_login_from_a_new_browser_notices_the_account,
	the_tenth_failure_blocks_the_pair_and_notices_the_account,
	a_lockout_notices_nobody_for_an_unknown_or_ineligible_identifier,
	second_factor_failures_that_block_the_pair_notice_the_account,
	recovery_failures_that_block_the_pair_notice_the_account,
	enrolling_a_totp_factor_notices_the_account,
	enrolling_an_email_factor_notices_the_account,
	a_password_recovery_notices_the_account_of_the_change,
	a_failed_notice_never_breaks_the_login_and_is_not_retried,
	a_failed_lockout_notice_does_not_change_the_lockout,
	a_failed_enrollment_notice_does_not_break_the_enrollment,
	a_failed_password_change_notice_does_not_break_the_recovery,
	a_notice_that_does_not_answer_does_not_hold_the_flow,
	a_notice_carries_only_its_kind,
);

// --- helpers ---

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

fn next() -> usize {
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	NEXT.fetch_add(1, Ordering::SeqCst)
}

fn new_request(h: &FlowHarness) -> PendingRequestId {
	h.request(&format!("req-{}", next()), "")
}

fn context() -> RequestContext {
	RequestContext::none()
		.with_ip(SourceIp::new(IP.parse().expect("ip")))
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

fn code(raw: &str) -> SecretText {
	SecretText::new(raw)
}

async fn login_ok(h: &FlowHarness, who: &str, password: &str, browser: &BrowserId) {
	let request = new_request(h);
	match h.login(&request, who, password, browser).await {
		Ok(LoginOutcome::Authenticated { .. }) => {}
		other => panic!("expected a session, got {other:?}"),
	}
}

/// The password step of `eva` (a second factor) and who asks afterwards.
async fn pending_of_eva(
	h: &FlowHarness,
	factors: &[FactorKind],
	browser: &BrowserId,
) -> StepContext {
	h.identity.add(EVA, EVA_PASSWORD, FakeState::Active, false);
	h.identity.set_factors(EVA, factors);
	let request = new_request(h);
	let handle = h.password_step(&request, EVA, EVA_PASSWORD, browser).await;
	h.step(&request, &handle, browser)
}

fn wrong_password_login(
	h: &FlowHarness,
	who: &str,
	browser: &BrowserId,
) -> impl Future<Output = Result<LoginOutcome, LoginError>> {
	let request = new_request(h);
	let command = h.command(&request, who, "Mala#Clave1", browser, IP);
	let flow = h.flow.clone();
	async move { flow.login(command).await }
}

use std::future::Future;

// --- FR-073, FR-074 ---

// FR-073: unknown browser: a notice of a new browser
async fn a_login_from_a_new_browser_notices_the_account(h: FlowHarness) {
	let browser = browser();
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::NewBrowser]);
	assert!(h.notices_of(LUIS).is_empty());
	// the result went back all the same (FR-076)
	let again = self::browser();
	login_ok(&h, ANA, ANA_PASSWORD, &again).await;
	assert_eq!(
		h.notices_of(ANA),
		vec![SecurityNotice::NewBrowser, SecurityNotice::NewBrowser]
	);
}

// FR-073, FR-074, BR-016: known for 90 days from the last authentication with
// credentials
async fn a_browser_is_known_for_ninety_days_from_the_last_authentication_with_credentials(
	h: FlowHarness,
) {
	let browser = browser();
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA).len(), 1);

	h.advance(30 * DAY);
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA).len(), 1, "known: no notice");

	// 89 days after the last authentication: still known, and renewed
	h.advance(89 * DAY);
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA).len(), 1, "89 days: no notice");

	// exactly 90 days is still known (inclusive); one second more is not
	h.advance(90 * DAY);
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA).len(), 1, "exactly 90 days: no notice");
	h.advance(90 * DAY + 1);
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA).len(), 2, "90 days: notice");
}

// FR-073: the notice goes to the address the owner keeps
async fn the_notice_goes_to_the_address_of_the_account_not_to_what_was_typed(h: FlowHarness) {
	let browser = browser();
	login_ok(&h, "  ANA@YIMALL.CO ", ANA_PASSWORD, &browser).await;
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::NewBrowser]);
	assert_eq!(h.mail.sent().len(), 1);
	assert_eq!(h.mail.sent()[0].recipient.as_str(), ANA);
}

// FR-073: the authentication with a second factor is also with credentials
async fn a_second_factor_login_from_a_new_browser_notices_the_account(h: FlowHarness) {
	let browser = browser();
	let ctx = pending_of_eva(&h, &[FactorKind::Totp], &browser).await;
	assert!(h.notices_of(EVA).is_empty(), "no session yet: no notice");
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(h.notices_of(EVA), vec![SecurityNotice::NewBrowser]);
}

// --- FR-072 ---

// FR-072, BR-011: the failure that blocks the pair tells the account, once
async fn the_tenth_failure_blocks_the_pair_and_notices_the_account(h: FlowHarness) {
	let browser = browser();
	for n in 1..=9 {
		assert!(matches!(
			wrong_password_login(&h, ANA, &browser).await,
			Err(LoginError::InvalidCredentials)
		));
		assert!(h.notices_of(ANA).is_empty(), "failure {n}");
	}
	assert!(matches!(
		wrong_password_login(&h, ANA, &browser).await,
		Err(LoginError::InvalidCredentials)
	));
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::Lockout]);
	// the blocked attempts that follow do not tell again
	for _ in 0..3 {
		assert!(matches!(
			wrong_password_login(&h, ANA, &browser).await,
			Err(LoginError::Blocked { .. })
		));
	}
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::Lockout]);
}

// FR-072: only "a pair whose identifier corresponds to an account" (an active
// one, decision 18)
async fn a_lockout_notices_nobody_for_an_unknown_or_ineligible_identifier(h: FlowHarness) {
	h.identity
		.add("baja@yimall.co", "Camion#2026", FakeState::Inactive, false);
	let browser = browser();
	for who in ["nadie@yimall.co", "baja@yimall.co", ""] {
		for _ in 0..10 {
			let _ = wrong_password_login(&h, who, &browser).await;
		}
	}
	assert!(h.mail.sent().is_empty());
}

// FR-070, FR-072: the failures of the second factor count for the same pair
async fn second_factor_failures_that_block_the_pair_notice_the_account(h: FlowHarness) {
	let browser = browser();
	let ctx = pending_of_eva(&h, &[FactorKind::Totp], &browser).await;
	for _ in 0..9 {
		let _ = h
			.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code("000000"))
			.await;
	}
	assert!(h.notices_of(EVA).is_empty());
	let _ = h
		.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code("000000"))
		.await;
	assert_eq!(h.notices_of(EVA), vec![SecurityNotice::Lockout]);
}

// FR-070, FR-072: the failures of the recovery code count too
async fn recovery_failures_that_block_the_pair_notice_the_account(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	for _ in 0..10 {
		let _ = h
			.recovery
			.verify_code(CodeCommand {
				request_id: request.clone(),
				identifier: ANA.to_owned(),
				code: code("123456"),
				browser: browser.hash(),
				context: context(),
			})
			.await;
	}
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::Lockout]);
	// the identifier of nobody tells nobody
	for _ in 0..10 {
		let _ = h
			.recovery
			.verify_code(CodeCommand {
				request_id: request.clone(),
				identifier: "nadie@yimall.co".to_owned(),
				code: code("123456"),
				browser: browser.hash(),
				context: context(),
			})
			.await;
	}
	assert!(h.notices_of("nadie@yimall.co").is_empty());
	assert_eq!(h.notices_of(ANA).len(), 1);
}

// --- FR-075 ---

async fn enrolling(h: &FlowHarness, browser: &BrowserId) -> StepContext {
	let request = h.request_with(&format!("req-{}", next()), |r| {
		r.acr_values = vec![Acr::Mfa];
	});
	let handle = match h.login(&request, ANA, ANA_PASSWORD, browser).await {
		Ok(LoginOutcome::EnrollmentRequired { pending }) => pending,
		other => panic!("expected an enrollment, got {other:?}"),
	};
	h.step(&request, &handle, browser)
}

// FR-075: a TOTP factor was stored
async fn enrolling_a_totp_factor_notices_the_account(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	assert!(h.notices_of(ANA).is_empty(), "begun is not enrolled");
	// a wrong confirmation enrolls nothing and tells nothing
	let _ = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code("000000"))
		.await;
	assert!(h.notices_of(ANA).is_empty());
	h.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.unwrap();
	assert_eq!(
		h.notices_of(ANA),
		vec![SecurityNotice::FactorEnrolled, SecurityNotice::NewBrowser]
	);
}

// FR-075: an email factor was stored
async fn enrolling_an_email_factor_notices_the_account(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor
		.send_code(&ctx, PendingStep::Enrollment)
		.await
		.unwrap();
	let mailed = h.last_code(ANA);
	h.second_factor
		.confirm_enrollment(&ctx, FactorKind::Email, &code(&mailed))
		.await
		.unwrap();
	assert_eq!(
		h.notices_of(ANA),
		vec![SecurityNotice::FactorEnrolled, SecurityNotice::NewBrowser]
	);
}

// FR-075, FR-066: the password changed by the recovery
async fn a_password_recovery_notices_the_account_of_the_change(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	h.recovery
		.request_code(RecoveryRequest {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			context: context(),
		})
		.await
		.unwrap();
	h.recovery.finish_deliveries().await;
	let mailed = h.last_code(ANA);
	let started = h
		.recovery
		.verify_code(CodeCommand {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			code: code(&mailed),
			browser: browser.hash(),
			context: context(),
		})
		.await
		.unwrap();
	assert!(h.notices_of(ANA).is_empty(), "nothing changed yet");
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	// a refused password changes nothing and tells nothing
	let _ = h
		.recovery
		.set_password(
			&ctx,
			PasswordCommand {
				password: code("corta"),
				close_session: None,
			},
		)
		.await;
	assert!(h.notices_of(ANA).is_empty());
	h.recovery
		.set_password(
			&ctx,
			PasswordCommand {
				password: code("Camion#2027"),
				close_session: None,
			},
		)
		.await
		.unwrap();
	assert_eq!(h.notices_of(ANA), vec![SecurityNotice::PasswordChanged]);
	assert!(h.notices_of(LUIS).is_empty());
}

// --- FR-076, BR-017 ---

// FR-076: the mailer refuses: the flow goes on, the result goes to
// `authorization`, and the send is tried once
async fn a_failed_notice_never_breaks_the_login_and_is_not_retried(h: FlowHarness) {
	h.fail_mail.store(true, Ordering::SeqCst);
	let browser = browser();
	let request = new_request(&h);
	let outcome = h.login(&request, ANA, ANA_PASSWORD, &browser).await;
	assert!(matches!(outcome, Ok(LoginOutcome::Authenticated { .. })));
	assert!(matches!(
		h.delivered(&request).as_slice(),
		[AuthenticationOutcome::Authenticated(_)]
	));
	assert_eq!(h.mail_attempts.load(Ordering::SeqCst), 1, "no retry");
	assert!(h.mail.sent().is_empty());
}

// FR-076: the lockout stands whatever happens to the notice
async fn a_failed_lockout_notice_does_not_change_the_lockout(h: FlowHarness) {
	h.fail_mail.store(true, Ordering::SeqCst);
	let browser = browser();
	for _ in 0..10 {
		assert!(matches!(
			wrong_password_login(&h, ANA, &browser).await,
			Err(LoginError::InvalidCredentials)
		));
	}
	assert_eq!(h.mail_attempts.load(Ordering::SeqCst), 1, "no retry");
	assert!(matches!(
		wrong_password_login(&h, ANA, &browser).await,
		Err(LoginError::Blocked { .. })
	));
}

// FR-076: the enrollment completes with its backup codes
async fn a_failed_enrollment_notice_does_not_break_the_enrollment(h: FlowHarness) {
	let browser = browser();
	let ctx = enrolling(&h, &browser).await;
	h.second_factor.begin_totp(&ctx).await.unwrap();
	h.fail_mail.store(true, Ordering::SeqCst);
	let enrolled = h
		.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &code(ENROLL_CODE))
		.await
		.expect("the enrollment goes on");
	assert_eq!(enrolled.backup_codes.len(), 10);
	assert!(h.identity.backup_generated(ANA));
	assert!(matches!(
		h.delivered(&ctx.request_id).as_slice(),
		[AuthenticationOutcome::Authenticated(_)]
	));
	// the factor notice and the new browser notice: once each
	assert_eq!(h.mail_attempts.load(Ordering::SeqCst), 2);
}

// FR-076: the password is the user's and the sessions are closed whatever
// happens to the notice
async fn a_failed_password_change_notice_does_not_break_the_recovery(h: FlowHarness) {
	let browser = browser();
	let other = self::browser();
	h.sign_in(ANA, ANA_PASSWORD, &other).await;
	h.mail.clear();
	let request = new_request(&h);
	h.recovery
		.request_code(RecoveryRequest {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			context: context(),
		})
		.await
		.unwrap();
	h.recovery.finish_deliveries().await;
	let mailed = h.last_code(ANA);
	let started = h
		.recovery
		.verify_code(CodeCommand {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			code: code(&mailed),
			browser: browser.hash(),
			context: context(),
		})
		.await
		.unwrap();
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	h.fail_mail.store(true, Ordering::SeqCst);
	let before = h.mail_attempts.load(Ordering::SeqCst);
	let recovered = h
		.recovery
		.set_password(
			&ctx,
			PasswordCommand {
				password: code("Camion#2027"),
				close_session: None,
			},
		)
		.await
		.expect("the recovery goes on");
	assert!(recovered.session.is_some());
	assert_eq!(h.identity.password_of(ANA), "Camion#2027");
	assert_eq!(
		h.mail_attempts.load(Ordering::SeqCst) - before,
		1,
		"no retry"
	);
	assert!(h.notices_of(ANA).is_empty());
}

// BR-017, BR-029: a notice that does not answer is a failed one
async fn a_notice_that_does_not_answer_does_not_hold_the_flow(h: FlowHarness) {
	h.mail_delay.store(2_000, Ordering::SeqCst);
	let browser = browser();
	let request = new_request(&h);
	let started = Instant::now();
	let outcome = h.login(&request, ANA, ANA_PASSWORD, &browser).await;
	assert!(matches!(outcome, Ok(LoginOutcome::Authenticated { .. })));
	assert!(
		started.elapsed() < Duration::from_millis(1_500),
		"the notice held the flow for {:?}",
		started.elapsed()
	);
}

// US-011: the SPEC defines no content: a notice is its kind, with no code, no
// link, no hash and no address of the client
async fn a_notice_carries_only_its_kind(h: FlowHarness) {
	let browser = browser();
	login_ok(&h, ANA, ANA_PASSWORD, &browser).await;
	let shown = format!("{:?}", h.mail.sent());
	assert!(shown.contains("NewBrowser"), "{shown}");
	assert!(!shown.contains(IP), "{shown}");
	assert!(!shown.contains(ANA_PASSWORD), "{shown}");
	assert!(!shown.contains("Mozilla"), "{shown}");
}
