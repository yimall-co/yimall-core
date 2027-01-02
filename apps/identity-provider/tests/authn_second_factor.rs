//! Second factor of a login (US-004: FR-027 to FR-039, BR-004, BR-005, BR-008,
//! BR-011, BR-017, BR-029): the real use cases over memory and, with
//! `TEST_DATABASE_URL`, over PostgreSQL, with a manual clock, the provisional
//! in-memory `authorization` and a fake `identity-and-accounts`. The
//! enrollment (US-005) is in `authn_factor_enrollment.rs`; the real ACL in
//! `authn_identity_acl.rs`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::atomic::Ordering;
use std::time::Duration;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FakeState, FlowHarness, IP, LUIS, LUIS_PASSWORD, T0, TOTP_CODE};
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, EmailContent, FactorKind, PendingRequestId, PromptSet,
};
use identity_provider::authentication::application::{
	LoginError, NextStep, SecondFactorKind, StepContext, StepError,
};
use identity_provider::authentication::domain::{
	Acr, AttemptKey, BrowserId, CloseCause, NewPendingLogin, PendingLogin, PendingLoginHandle,
	PendingStep, Reauthentication, RequestContext, SecretText, Session, SessionCookie, SessionId,
	SlotCookie, SourceIp, Subject,
};
use identity_provider::shared_kernel::Timestamp;

const MIN: i64 = 60;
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
	a_correct_password_alone_opens_no_session_and_the_handle_is_bound,
	the_handle_dies_with_its_ten_minutes,
	only_the_enrolled_factors_are_offered,
	every_second_factor_kind_authenticates_with_mfa,
	a_requested_mfa_is_never_skipped,
	a_wrong_code_is_rejected_and_the_login_stays_open,
	a_used_totp_or_backup_code_does_not_serve_again,
	the_handle_is_single_use,
	factor_failures_share_the_counter_of_the_password,
	a_blocked_pair_is_rejected_before_any_code_is_checked,
	the_email_code_is_mailed_for_ten_minutes_and_stored_only_as_a_hash,
	a_new_email_code_invalidates_the_previous_one,
	the_fourth_send_in_fifteen_minutes_is_rejected_and_says_when,
	the_send_limit_is_shared_between_purposes_and_accounts_are_independent,
	an_email_code_is_valid_up_to_the_tenth_minute,
	an_email_code_is_single_use,
	four_failures_keep_the_email_code_alive_and_the_fifth_kills_it,
	an_email_code_of_another_account_is_not_accepted,
	a_mail_failure_offers_the_other_factors_and_authenticates_nobody,
	an_email_code_needs_the_email_factor,
	a_disabled_account_does_not_authenticate_at_the_second_factor,
	an_account_deactivated_during_the_second_factor_keeps_no_session,
	an_unreachable_identity_fails_closed_at_the_second_factor,
	a_gone_request_stops_the_second_factor,
	a_password_change_discards_the_logins_halfway,
	a_late_password_change_notice_keeps_the_logins_with_the_new_password,
	a_login_halfway_does_not_outrun_a_late_password_change_notice,
	a_password_changed_during_the_second_factor_keeps_no_session,
	a_password_changed_during_the_login_keeps_no_session,
	a_step_up_waits_for_a_closing_without_holding_its_browser,
	the_browser_limit_is_checked_before_a_code_is_spent,
	a_second_factor_reauthenticates_the_session_of_the_account,
	nothing_secret_reaches_a_debug_representation,
	a_step_up_raises_the_session_to_mfa_without_touching_auth_time_and_rotates_the_cookie,
	a_failed_step_up_changes_nothing_and_counts_as_a_failure,
	the_step_up_handle_is_bound_and_single_use,
	a_step_up_is_refused_for_a_closed_expired_or_already_mfa_session,
	a_step_up_only_touches_the_session_it_was_started_for,
	a_step_up_handle_of_a_session_of_another_account_is_refused,
	two_verifications_of_the_same_handle_authenticate_once,
	two_verifications_of_the_same_step_up_handle_step_up_once,
	a_second_factor_login_does_not_take_a_presented_slot,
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

/// An account with the given factors that is not logged in.
fn eva(h: &FlowHarness, factors: &[FactorKind]) -> Subject {
	let sub = h.identity.add(EVA, EVA_PASSWORD, FakeState::Active, false);
	h.identity.set_factors(EVA, factors);
	sub
}

/// The password step of `eva` for a fresh request: who asks afterwards.
async fn pending(h: &FlowHarness, browser: &BrowserId) -> StepContext {
	let request = h.request(&format!("req-{}", next()), "");
	let handle = h.password_step(&request, EVA, EVA_PASSWORD, browser).await;
	h.step(&request, &handle, browser)
}

fn next() -> usize {
	use std::sync::atomic::AtomicUsize;
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	NEXT.fetch_add(1, Ordering::SeqCst)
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

async fn failures(h: &FlowHarness, identifier: &str) -> usize {
	let key = AttemptKey::of(identifier, SourceIp::new(IP.parse().unwrap()));
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.count_failures_after(&key, at(-1))
		.await
		.expect("count")
}

fn wrong_code_for(right: &str) -> String {
	if right == "000000" {
		"000001".to_owned()
	} else {
		"000000".to_owned()
	}
}

async fn send(h: &FlowHarness, ctx: &StepContext) -> Result<(), StepError> {
	h.second_factor
		.send_code(ctx, PendingStep::SecondFactor)
		.await
		.map(|_| ())
}

fn delivered_acr(h: &FlowHarness, ctx: &StepContext) -> Vec<Acr> {
	h.delivered(&ctx.request_id)
		.into_iter()
		.map(|outcome| match outcome {
			AuthenticationOutcome::Authenticated(result) => result.acr,
			other => panic!("unexpected outcome {other:?}"),
		})
		.collect()
}

// --- FR-101 of US-018: the password changed halfway ---

async fn change_password(h: &FlowHarness, changed_at: Timestamp) {
	h.flow
		.close_sessions_of_account(&h.sub(EVA), CloseCause::PasswordChange, Some(changed_at))
		.await
		.unwrap();
}

// The second factor does not rescue a login that passed the old password,
// however long after the change it arrives
async fn a_password_change_discards_the_logins_halfway(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.identity.set_factors(LUIS, &[FactorKind::Totp]);
	let other_browser = self::browser();
	let request = h.request(&format!("req-{}", next()), "");
	let handle = h
		.password_step(&request, LUIS, LUIS_PASSWORD, &other_browser)
		.await;
	let other = h.step(&request, &handle, &other_browser);
	h.advance(1);
	change_password(&h, h.now()).await;
	h.advance(60);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	// another account goes on
	h.second_factor
		.verify(&other, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
}

// FR-103: late or repeated, it leaves what started with the new password
async fn a_late_password_change_notice_keeps_the_logins_with_the_new_password(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let changed_at = h.now();
	h.advance(60);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	change_password(&h, changed_at).await;
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(valid_sessions(&h, &browser).await, 1);
}

// The notice did not arrive yet, but the owner knows: no code is spent
async fn a_login_halfway_does_not_outrun_a_late_password_change_notice(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.advance(1);
	h.identity.password_changed(EVA, h.now());
	h.advance(60);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(h.identity.factor_calls(), 0);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
}

// The change comes after the first look at the account: the second one, with
// the session already stored, closes it
async fn a_password_changed_during_the_second_factor_keeps_no_session(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.identity.change_password_after_next_read(EVA, h.now());
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
}

async fn a_password_changed_during_the_login_keeps_no_session(h: FlowHarness) {
	let browser = browser();
	h.identity.password_changed(ANA, h.now());
	let request = h.request(&format!("req-{}", next()), "");
	assert!(matches!(
		h.login(&request, ANA, ANA_PASSWORD, &browser).await,
		Err(LoginError::InvalidCredentials)
	));
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	// a second later it can only be the new one
	h.advance(1);
	h.login(&request, ANA, ANA_PASSWORD, &browser)
		.await
		.unwrap();
}

// A closing takes the pending login and then the browser. A step-up that took
// them in the other order would hold the browser while it waits for the login:
// each would wait for the other
async fn a_step_up_waits_for_a_closing_without_holding_its_browser(h: FlowHarness) {
	let browser = browser();
	let (_, ctx) = step_up_started(&h, &browser, 1).await;
	// time for the closing to get in once the code is being checked
	h.identity.set_delay(Duration::from_millis(400));
	let totp = code(TOTP_CODE);
	let step_up = h.second_factor.verify(&ctx, SecondFactorKind::Totp, &totp);
	let closing = async {
		while h.identity.factor_calls() == 0 {
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
		let mut tx = h.stores.uow.begin().await.unwrap();
		tx.pending_logins()
			.delete_of_account(&h.sub(ANA), None)
			.await
			.unwrap();
		// the step-up is now waiting for that row
		tokio::time::sleep(Duration::from_millis(700)).await;
		tokio::time::timeout(
			Duration::from_millis(500),
			tx.sessions().lock_browser(&browser.hash()),
		)
		.await
		.expect("the step-up does not hold the browser")
		.unwrap();
		tx.commit().await.unwrap();
	};
	let (step_up, ()) = tokio::join!(step_up, closing);
	assert_eq!(step_up.unwrap_err(), StepError::PendingInvalid);
}

// --- FR-027 ---

// FR-027, FR-046: the password does not authenticate; the handle opens nothing
// outside its request and browser
async fn a_correct_password_alone_opens_no_session_and_the_handle_is_bound(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());

	let other_request = h.request("req-other", "");
	let other_browser = self::browser();
	let stranger = harness_handle(&h, &ctx, Some(&other_request), None, Some(&other_browser)).await;
	for (what, step) in [
		("another request", &stranger.0),
		("another browser", &stranger.1),
		("an unknown handle", &stranger.2),
	] {
		assert_eq!(
			h.second_factor
				.verify(step, SecondFactorKind::Totp, &code(TOTP_CODE))
				.await
				.unwrap_err(),
			StepError::PendingInvalid,
			"{what}"
		);
	}
	assert_eq!(h.identity.factor_calls(), 0, "nothing was checked");
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	// the right request and browser do work
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the legitimate holder authenticates");
}

/// Contexts that differ from `ctx` in the request, in the browser and in the
/// handle.
async fn harness_handle(
	h: &FlowHarness,
	ctx: &StepContext,
	request: Option<&PendingRequestId>,
	_unused: Option<()>,
	browser: Option<&BrowserId>,
) -> (StepContext, StepContext, StepContext) {
	let mut other_request = ctx.clone();
	other_request.request_id = request.expect("request").clone();
	let mut other_browser = ctx.clone();
	other_browser.browser = browser.expect("browser").hash();
	let mut other_handle = ctx.clone();
	other_handle.handle =
		identity_provider::authentication::domain::PendingLoginHandle::generate().unwrap();
	let _ = h;
	(other_request, other_browser, other_handle)
}

// The pending login lives 10 minutes (the request of authorization lives as
// long: it is created later so only the handle expires)
async fn the_handle_dies_with_its_ten_minutes(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let request = PendingRequestId::parse("req-late").unwrap();
	h.authorization.add_request_created_at(
		identity_provider::authentication::application::ports::PendingRequest {
			id: request.clone(),
			prompt: PromptSet::default(),
			max_age: None,
			acr_values: Vec::new(),
			login_hint: None,
			id_token_hint_sub: None,
			client_id: None,
		},
		at(300),
	);
	let handle = h.password_step(&request, EVA, EVA_PASSWORD, &browser).await;
	let ctx = h.step(&request, &handle, &browser);
	h.advance(599);
	assert!(h.second_factor.options(&ctx).await.is_ok(), "still alive");
	h.advance(1);
	assert_eq!(
		h.second_factor.options(&ctx).await.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
}

// --- FR-029 ---

async fn only_the_enrolled_factors_are_offered(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let totp = pending(&h, &browser).await;
	let options = h.second_factor.options(&totp).await.unwrap();
	assert_eq!(options.factors, [FactorKind::Totp]);
	assert!(options.backup_code);

	h.identity.set_factors(EVA, &[FactorKind::Email]);
	let email = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor.options(&email).await.unwrap().factors,
		[FactorKind::Email]
	);

	h.identity
		.set_factors(EVA, &[FactorKind::Totp, FactorKind::Email]);
	let both = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor.options(&both).await.unwrap().factors,
		[FactorKind::Totp, FactorKind::Email]
	);
	// an enrollment handle is not a second-factor handle
	h.identity.set_factors(EVA, &[]);
	let mfa = h.request_with("req-mfa", |r| r.acr_values = vec![Acr::Mfa]);
	let handle = h.password_step(&mfa, EVA, EVA_PASSWORD, &browser).await;
	assert_eq!(
		h.second_factor
			.options(&h.step(&mfa, &handle, &browser))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
}

// --- FR-035 to FR-038, BR-005 ---

// FR-038: every kind of second factor gives `acr` mfa and `amr` pwd, otp, mfa
async fn every_second_factor_kind_authenticates_with_mfa(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	h.identity.set_backup_codes(EVA, &["respaldo-01"]);
	for kind in [
		SecondFactorKind::Totp,
		SecondFactorKind::EmailCode,
		SecondFactorKind::BackupCode,
	] {
		let browser = browser();
		let ctx = pending(&h, &browser).await;
		let presented = match kind {
			SecondFactorKind::Totp => {
				h.identity
					.set_factors(EVA, &[FactorKind::Totp, FactorKind::Email]);
				TOTP_CODE.to_owned()
			}
			SecondFactorKind::EmailCode => {
				send(&h, &ctx).await.expect("send");
				h.last_code(EVA)
			}
			SecondFactorKind::BackupCode => "respaldo-01".to_owned(),
		};
		let completed = h
			.second_factor
			.verify(&ctx, kind, &code(&presented))
			.await
			.unwrap_or_else(|error| panic!("{kind:?}: {error:?}"));
		// the session, the cookie and the result handed to authorization
		let view = h
			.stores
			.queries
			.find_valid_by_cookie(&completed.session_cookie.hash(), h.now())
			.await
			.unwrap()
			.unwrap_or_else(|| panic!("{kind:?}: the cookie opens the session"));
		assert_eq!((view.acr, view.auth_time), (Acr::Mfa, h.now()), "{kind:?}");
		assert_eq!(view.acr.amr_values(), ["pwd", "otp", "mfa"]);
		let delivered = h.delivered(&ctx.request_id);
		let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
			panic!("{kind:?}: one result with a user, got {delivered:?}");
		};
		assert_eq!((result.acr, result.sid.clone()), (Acr::Mfa, view.sid));
		assert_eq!(result.sub, h.sub(EVA));
		assert!(!completed.new_browser || valid_sessions(&h, &browser).await == 1);
		h.advance(1);
		// the next iteration needs a TOTP that was not used yet
		h.identity
			.set_factors(EVA, &[FactorKind::Totp, FactorKind::Email]);
	}
}

// BR-004: with `mfa` requested the second factor is still asked, and the
// session only exists after it
async fn a_requested_mfa_is_never_skipped(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let mfa = h.request_with("req-mfa", |r| r.acr_values = vec![Acr::Mfa]);
	let handle = h.password_step(&mfa, EVA, EVA_PASSWORD, &browser).await;
	let ctx = h.step(&mfa, &handle, &browser);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&mfa).is_empty());
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(delivered_acr(&h, &ctx), [Acr::Mfa]);
	assert_eq!(valid_sessions(&h, &browser).await, 1);
}

// FR-070: a rejected code is a failure and nothing authenticates; the login
// stays open for the right code
async fn a_wrong_code_is_rejected_and_the_login_stays_open(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	for presented in ["", "   ", "12345", "000000", "abcdef"] {
		assert_eq!(
			h.second_factor
				.verify(&ctx, SecondFactorKind::Totp, &code(presented))
				.await
				.unwrap_err(),
			StepError::InvalidCode,
			"{presented:?}"
		);
	}
	assert_eq!(failures(&h, EVA).await, 5);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::BackupCode, &code("respaldo-99"))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the right code still works");
}

// FR-036, FR-037: a TOTP is not reused; a backup code is used once
async fn a_used_totp_or_backup_code_does_not_serve_again(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	h.identity.set_backup_codes(EVA, &["respaldo-01"]);
	let browser = browser();
	let first = pending(&h, &browser).await;
	h.second_factor
		.verify(&first, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	let second = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.verify(&second, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	h.second_factor
		.verify(&second, SecondFactorKind::BackupCode, &code("respaldo-01"))
		.await
		.unwrap();
	let third = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.verify(&third, SecondFactorKind::BackupCode, &code("respaldo-01"))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
}

// A handle that led to an authentication is gone
async fn the_handle_is_single_use(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	h.identity
		.set_backup_codes(EVA, &["respaldo-01", "respaldo-02"]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(h.delivered(&ctx.request_id).len(), 1);
	for presented in ["respaldo-01", "respaldo-02"] {
		assert_eq!(
			h.second_factor
				.verify(&ctx, SecondFactorKind::BackupCode, &code(presented))
				.await
				.unwrap_err(),
			StepError::PendingInvalid,
			"a second authentication with the same handle"
		);
	}
	assert_eq!(h.delivered(&ctx.request_id).len(), 1, "no second result");
	assert!(h.second_factor.options(&ctx).await.is_err());
	assert_eq!(valid_sessions(&h, &browser).await, 1);
}

// BR-011, FR-070: the failures of the password and of the factor are one
// counter per (identifier, IP) pair
async fn factor_failures_share_the_counter_of_the_password(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	for _ in 0..9 {
		let request = h.request(&format!("req-{}", next()), "");
		let outcome = h.login(&request, EVA, "wrong", &browser).await;
		assert!(matches!(outcome, Err(LoginError::InvalidCredentials)));
	}
	let ctx = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code("000000"))
			.await
			.unwrap_err(),
		StepError::InvalidCode,
		"the tenth failure still answers 401 (decision 13)"
	);
	assert_eq!(failures(&h, EVA).await, 10);
	assert_eq!(
		h.stores
			.lockout
			.blocked_until(
				&AttemptKey::of(EVA, SourceIp::new(IP.parse().unwrap())),
				h.now()
			)
			.await
			.unwrap(),
		Some(at(300))
	);
	let other_ip = {
		let mut other = ctx.clone();
		other.context = identity_provider::authentication::domain::RequestContext::none()
			.with_ip(SourceIp::new("198.51.100.7".parse().unwrap()));
		other
	};
	h.second_factor
		.verify(&other_ip, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("another IP is another pair");
}

// FR-071: no code is checked while the pair is blocked
async fn a_blocked_pair_is_rejected_before_any_code_is_checked(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.unwrap();
	let mailed = h.last_code(EVA);
	for _ in 0..10 {
		let _ = h
			.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code("000000"))
			.await;
	}
	let calls = h.identity.factor_calls();
	let verifies = h.code_hasher.verifies.load(Ordering::SeqCst);
	h.advance(10);
	for (kind, presented) in [
		(SecondFactorKind::Totp, TOTP_CODE.to_owned()),
		(SecondFactorKind::EmailCode, mailed.clone()),
		(SecondFactorKind::BackupCode, "respaldo-01".to_owned()),
	] {
		let error = h
			.second_factor
			.verify(&ctx, kind, &code(&presented))
			.await
			.unwrap_err();
		assert_eq!(
			error,
			StepError::Blocked {
				remaining_secs: 290
			},
			"{kind:?}"
		);
	}
	assert_eq!(h.identity.factor_calls(), calls, "identity was not asked");
	assert_eq!(h.code_hasher.verifies.load(Ordering::SeqCst), verifies);
	assert_eq!(
		failures(&h, EVA).await,
		10,
		"a blocked attempt is not a failure"
	);
	// the block ends after 300 s and the unused code was not consumed
	h.advance(290);
	h.second_factor
		.verify(&ctx, SecondFactorKind::EmailCode, &code(&mailed))
		.await
		.expect("the code survived the block");
}

// --- FR-030 to FR-034, BR-008, BR-029 ---

// FR-030, section 12: 6 digits, valid until 10:10, only the hash is stored
async fn the_email_code_is_mailed_for_ten_minutes_and_stored_only_as_a_hash(h: FlowHarness) {
	let sub = eva(&h, &[FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	let sent = h
		.second_factor
		.send_code(&ctx, PendingStep::SecondFactor)
		.await
		.unwrap();
	assert_eq!(sent.expires_at, at(600));
	let mail = h.mail.sent();
	assert_eq!(mail.len(), 1);
	assert_eq!(mail[0].recipient.as_str(), EVA);
	let EmailContent::OneTimeCode { purpose, code } = &mail[0].content else {
		panic!("a one-time code");
	};
	assert_eq!(
		*purpose,
		identity_provider::authentication::domain::CodePurpose::SecondFactor
	);
	assert!(
		code.expose().len() == 6 && code.expose().bytes().all(|b| b.is_ascii_digit()),
		"6 digits"
	);
	let mut tx = h.stores.uow.begin().await.unwrap();
	let stored = tx.email_codes().find(&sub).await.unwrap().expect("stored");
	assert!(!stored.hash().as_str().contains(code.expose()));
	assert_eq!(stored.expires_at(), at(600));
	assert_eq!(stored.attempts(), 0);
	assert_eq!(h.code_hasher.hashes.load(Ordering::SeqCst), 1);
}

// FR-031: a new code invalidates the previous one
async fn a_new_email_code_invalidates_the_previous_one(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.unwrap();
	let old = h.last_code(EVA);
	h.advance(1);
	send(&h, &ctx).await.unwrap();
	let new = h.last_code(EVA);
	if old == new {
		// a 1 in a million draw: the scenario cannot tell them apart
		return;
	}
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::EmailCode, &code(&old))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	h.second_factor
		.verify(&ctx, SecondFactorKind::EmailCode, &code(&new))
		.await
		.expect("the new code is accepted");
}

// FR-032: 10:00, 10:04, 10:08 and a request at 10:10 is refused until 10:15.
// Each request comes from a new login: a pending login lives 10 minutes only.
async fn the_fourth_send_in_fifteen_minutes_is_rejected_and_says_when(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	let browser = browser();
	for minute in [0, 4, 8] {
		h.advance(minute * MIN - (h.now().epoch_secs() - T0));
		let ctx = pending(&h, &browser).await;
		send(&h, &ctx)
			.await
			.unwrap_or_else(|e| panic!("{minute}: {e:?}"));
	}
	h.advance(2 * MIN);
	let ctx = pending(&h, &browser).await;
	assert_eq!(
		send(&h, &ctx).await.unwrap_err(),
		StepError::SendLimited {
			retry_at: at(15 * MIN),
			retry_after_secs: 300
		}
	);
	assert_eq!(h.mailed_codes(EVA).len(), 3, "nothing was mailed");
	// one second before the 15th minute still no; at the 15th minute yes
	h.advance(5 * MIN - 1);
	let ctx = pending(&h, &browser).await;
	assert_eq!(
		send(&h, &ctx).await.unwrap_err(),
		StepError::SendLimited {
			retry_at: at(15 * MIN),
			retry_after_secs: 1
		}
	);
	h.advance(1);
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.expect("the oldest left the window");
	assert_eq!(h.mailed_codes(EVA).len(), 4);
}

// BR-029: one limit per account for every purpose; other accounts unaffected
async fn the_send_limit_is_shared_between_purposes_and_accounts_are_independent(h: FlowHarness) {
	let sub = eva(&h, &[FactorKind::Email]);
	let browser = browser();
	// a recovery code at 10:00 and an enrollment code at 10:04, as the other
	// flows record them
	let mut tx = h.stores.uow.begin().await.unwrap();
	tx.email_codes().record_send(&sub, at(0)).await.unwrap();
	tx.email_codes()
		.record_send(&sub, at(4 * MIN))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	h.advance(8 * MIN);
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.expect("the third send of the account");
	h.advance(2 * MIN);
	let ctx = pending(&h, &browser).await;
	assert_eq!(
		send(&h, &ctx).await.unwrap_err(),
		StepError::SendLimited {
			retry_at: at(15 * MIN),
			retry_after_secs: 300
		}
	);
	// another account is not affected
	h.identity
		.add("otra@yimall.co", "Ruta#2026y", FakeState::Active, false);
	h.identity
		.set_factors("otra@yimall.co", &[FactorKind::Email]);
	let other_browser = self::browser();
	let request = h.request("req-otra", "");
	let handle = h
		.password_step(&request, "otra@yimall.co", "Ruta#2026y", &other_browser)
		.await;
	let other = h.step(&request, &handle, &other_browser);
	send(&h, &other).await.expect("independent limit");
}

// FR-033, BR-008: valid up to 10:09:59, expired at 10:10:00. The code is sent
// by one login and presented in the next one, so the pending login (10
// minutes as well) outlives the code.
async fn an_email_code_is_valid_up_to_the_tenth_minute(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	for (wait, accepted) in [(599, true), (600, false)] {
		let browser = browser();
		let first = pending(&h, &browser).await;
		send(&h, &first).await.unwrap();
		let mailed = h.last_code(EVA);
		h.advance(1);
		let second = pending(&h, &browser).await;
		h.advance(wait - 1);
		let result = h
			.second_factor
			.verify(&second, SecondFactorKind::EmailCode, &code(&mailed))
			.await;
		if accepted {
			result.expect("accepted one second before the tenth minute");
		} else {
			assert_eq!(
				result.unwrap_err(),
				StepError::InvalidCode,
				"expired at exactly the tenth minute"
			);
		}
		h.advance(20 * MIN);
	}
}

// FR-033: used codes do not serve again
async fn an_email_code_is_single_use(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	let browser = browser();
	let first = pending(&h, &browser).await;
	send(&h, &first).await.unwrap();
	let mailed = h.last_code(EVA);
	h.second_factor
		.verify(&first, SecondFactorKind::EmailCode, &code(&mailed))
		.await
		.unwrap();
	h.advance(1);
	let second = pending(&h, &browser).await;
	assert_eq!(
		h.second_factor
			.verify(&second, SecondFactorKind::EmailCode, &code(&mailed))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	let sub = h.sub(EVA);
	let mut tx = h.stores.uow.begin().await.unwrap();
	assert!(
		tx.email_codes().find(&sub).await.unwrap().is_none(),
		"deleted"
	);
}

// FR-034: the fifth failed attempt invalidates the code; four do not
async fn four_failures_keep_the_email_code_alive_and_the_fifth_kills_it(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.unwrap();
	let mailed = h.last_code(EVA);
	let wrong = wrong_code_for(&mailed);
	for _ in 0..4 {
		assert_eq!(
			h.second_factor
				.verify(&ctx, SecondFactorKind::EmailCode, &code(&wrong))
				.await
				.unwrap_err(),
			StepError::InvalidCode
		);
	}
	h.second_factor
		.verify(&ctx, SecondFactorKind::EmailCode, &code(&mailed))
		.await
		.expect("the fifth attempt, if right, is accepted");

	// five wrong ones kill it: the right one is rejected afterwards
	h.advance(1);
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.unwrap();
	let mailed = h.last_code(EVA);
	let wrong = wrong_code_for(&mailed);
	for _ in 0..5 {
		let _ = h
			.second_factor
			.verify(&ctx, SecondFactorKind::EmailCode, &code(&wrong))
			.await;
	}
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::EmailCode, &code(&mailed))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	let sub = h.sub(EVA);
	let mut tx = h.stores.uow.begin().await.unwrap();
	assert!(
		tx.email_codes().find(&sub).await.unwrap().is_none(),
		"section 12: an invalidated code is deleted"
	);
}

// A code belongs to its account
async fn an_email_code_of_another_account_is_not_accepted(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	h.identity
		.add("otra@yimall.co", "Ruta#2026y", FakeState::Active, false);
	h.identity
		.set_factors("otra@yimall.co", &[FactorKind::Email]);
	let (browser_a, browser_b) = (browser(), browser());
	let a = pending(&h, &browser_a).await;
	let request = h.request("req-otra", "");
	let handle = h
		.password_step(&request, "otra@yimall.co", "Ruta#2026y", &browser_b)
		.await;
	let b = h.step(&request, &handle, &browser_b);
	send(&h, &a).await.unwrap();
	let code_of_a = h.last_code(EVA);
	assert_eq!(
		h.second_factor
			.verify(&b, SecondFactorKind::EmailCode, &code(&code_of_a))
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	assert!(h.mailed_codes("otra@yimall.co").is_empty());
}

// FR-039, BR-017: the mail fails, the other factors are offered, nothing opens
async fn a_mail_failure_offers_the_other_factors_and_authenticates_nobody(h: FlowHarness) {
	let sub = eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.fail_mail.store(true, Ordering::SeqCst);
	assert_eq!(
		send(&h, &ctx).await.unwrap_err(),
		StepError::CodeNotSent {
			factors: vec![FactorKind::Totp]
		}
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
	let mut tx = h.stores.uow.begin().await.unwrap();
	assert!(
		tx.email_codes().find(&sub).await.unwrap().is_none(),
		"a code that never arrived is not left valid"
	);
	assert_eq!(
		tx.email_codes()
			.sends_after(&sub, at(-1))
			.await
			.unwrap()
			.len(),
		1,
		"the attempt counts against the limit"
	);
	drop(tx);
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the app code still works");
}

// FR-029: the email code is only for an account that enrolled it
async fn an_email_code_needs_the_email_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	assert_eq!(
		send(&h, &ctx).await.unwrap_err(),
		StepError::FactorNotAvailable
	);
	assert!(h.mail.sent().is_empty());
	assert_eq!(h.code_hasher.hashes.load(Ordering::SeqCst), 0);
}

// Section 13: the account is deactivated while the user is at the second factor
async fn a_disabled_account_does_not_authenticate_at_the_second_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.identity.set_state(EVA, FakeState::Inactive);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::AccountDisabled
	);
	assert_eq!(
		h.second_factor.options(&ctx).await.unwrap_err(),
		StepError::AccountDisabled
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
}

// The same, after the state was checked and while the code is verified
async fn an_account_deactivated_during_the_second_factor_keeps_no_session(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.identity.deactivate_after_next_read(EVA);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::AccountDisabled
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert!(h.delivered(&ctx.request_id).is_empty());
}

// FR-089, BR-017, BR-029: down or slower than 2 s is down
async fn an_unreachable_identity_fails_closed_at_the_second_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	let flow = h.second_factor_with_timeout(Duration::from_millis(60));
	h.identity.set_down(true);
	for error in [
		flow.options(&ctx).await.unwrap_err(),
		flow.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
	] {
		assert_eq!(error, StepError::Unavailable);
	}
	h.identity.set_down(false);
	h.identity.set_delay(Duration::from_millis(400));
	assert_eq!(
		flow.options(&ctx).await.unwrap_err(),
		StepError::Unavailable,
		"a slow identity counts as down"
	);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
	assert_eq!(failures(&h, EVA).await, 0, "an outage is not a failed code");
}

// FR-002, FR-090: the request is gone
async fn a_gone_request_stops_the_second_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.advance(601);
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::RequestNotFound
	);
	h.authorization.set_down(true);
	let fresh = pending_with_down(&h).await;
	assert_eq!(fresh, StepError::Unavailable);
	assert_eq!(valid_sessions(&h, &browser).await, 0);
}

async fn pending_with_down(h: &FlowHarness) -> StepError {
	let browser = browser();
	let ctx = StepContext {
		request_id: PendingRequestId::parse("req-x").unwrap(),
		handle: identity_provider::authentication::domain::PendingLoginHandle::generate().unwrap(),
		browser: browser.hash(),
		session_cookies: Vec::new(),
		context: h
			.step(
				&PendingRequestId::parse("req-x").unwrap(),
				&identity_provider::authentication::domain::PendingLoginHandle::generate().unwrap(),
				&browser,
			)
			.context,
	};
	h.second_factor.options(&ctx).await.unwrap_err()
}

// FR-050: a full browser is told before a code is spent; closing one frees it
async fn the_browser_limit_is_checked_before_a_code_is_spent(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let mut sids = Vec::new();
	for n in 0..5 {
		let email = format!("u{n}@yimall.co");
		h.identity
			.add(&email, "Ruta#2026z", FakeState::Active, false);
		sids.push(h.sign_in(&email, "Ruta#2026z", &browser).await);
	}
	let request = h.request("req-full", "");
	let full = h.login(&request, EVA, EVA_PASSWORD, &browser).await;
	let Err(LoginError::SessionLimitReached { sessions }) = full else {
		panic!("the sixth account must be asked to close one: {full:?}");
	};
	assert_eq!(sessions.len(), 5);
	assert_eq!(h.identity.factor_calls(), 0);

	let mut command = h.command(&request, EVA, EVA_PASSWORD, &browser, IP);
	command.close_session = Some(sids[2].clone());
	let handle = match h.flow.login(command).await {
		Ok(
			identity_provider::authentication::application::LoginOutcome::SecondFactorRequired {
				pending,
			},
		) => pending,
		other => panic!("expected the second factor, got {other:?}"),
	};
	assert_eq!(valid_sessions(&h, &browser).await, 5, "nothing closed yet");
	let ctx = h.step(&request, &handle, &browser);
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(
		valid_sessions(&h, &browser).await,
		5,
		"one closed, one opened"
	);
	let mut tx = h.stores.uow.begin().await.unwrap();
	let closed = tx.sessions().find_by_id(&sids[2]).await.unwrap().unwrap();
	assert!(closed.closed().is_some());
}

// FR-047, BR-025: the account already has a session in the browser
async fn a_second_factor_reauthenticates_the_session_of_the_account(h: FlowHarness) {
	eva(&h, &[]);
	let browser = browser();
	let sid = h.sign_in(EVA, EVA_PASSWORD, &browser).await;
	h.identity.set_factors(EVA, &[FactorKind::Totp]);
	h.advance(5 * MIN);
	let ctx = pending(&h, &browser).await;
	let completed = h
		.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	let delivered = h.delivered(&ctx.request_id);
	let [.., AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("a result");
	};
	assert_eq!(
		(result.sid.clone(), result.acr, result.auth_time),
		(sid, Acr::Mfa, at(5 * MIN))
	);
	assert_eq!(valid_sessions(&h, &browser).await, 1);
	let view = h
		.stores
		.queries
		.find_valid_by_cookie(&completed.session_cookie.hash(), h.now())
		.await
		.unwrap();
	assert!(view.is_some(), "the cookie rotated to the new value");
}

// --- FR-092: step-up of a `pwd` session ---

async fn session_of(h: &FlowHarness, sid: &SessionId) -> Session {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.sessions()
		.find_by_id(sid)
		.await
		.expect("find")
		.expect("the session exists")
}

/// A `pwd` session of ANA in `browser`, signed in `wait` seconds ago, whose
/// account got a factor afterwards, and the second-factor step of a request
/// that asks `mfa`.
async fn step_up_started(
	h: &FlowHarness,
	browser: &BrowserId,
	wait: i64,
) -> (SessionId, StepContext) {
	let sid = h.sign_in(ANA, ANA_PASSWORD, browser).await;
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	h.advance(wait);
	h.identity.reuse_totp();
	let id = h.request_with(&format!("req-step-{}", next()), |request| {
		request.acr_values = vec![Acr::Mfa];
		request.login_hint = Some(ANA.to_owned());
	});
	let Ok(NextStep::SecondFactor { pending }) = h.flow.resolve(&id, &h.cookies(browser)).await
	else {
		panic!("a pwd session asked for mfa must ask the second factor");
	};
	let ctx = h.step(&id, &pending, browser);
	(sid, ctx)
}

// FR-092, BR-005, BR-029: acr and amr go to mfa; sid, slot, created_at and
// auth_time stay; the cookie rotates and the old value opens nothing
async fn a_step_up_raises_the_session_to_mfa_without_touching_auth_time_and_rotates_the_cookie(
	h: FlowHarness,
) {
	let browser = browser();
	let (sid, ctx) = step_up_started(&h, &browser, 10 * MIN).await;
	let before = session_of(&h, &sid).await;
	assert_eq!(before.acr(), Acr::Pwd);
	assert!(
		h.delivered(&ctx.request_id).is_empty(),
		"nothing is handed back before the factor"
	);
	let old = SlotCookie::new(before.slot(), before.cookie_hash().clone());

	let completed = h
		.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the factor steps the session up");

	let after = session_of(&h, &sid).await;
	assert_eq!(after.acr(), Acr::Mfa);
	assert_eq!(after.acr().amr_values(), ["pwd", "otp", "mfa"]);
	assert_eq!(after.auth_time(), at(0), "auth_time does not change");
	assert_eq!(after.created_at(), before.created_at());
	assert_eq!(after.sid(), before.sid());
	assert_eq!(after.slot(), before.slot());
	assert_eq!(completed.slot, before.slot());
	assert!(!completed.new_browser);
	assert_eq!(after.last_seen_at(), at(10 * MIN), "the step-up is a use");
	assert_eq!(valid_sessions(&h, &browser).await, 1, "no second session");

	// the cookie rotated: the old value is dead and the new one opens it
	let fresh = SlotCookie::new(completed.slot, completed.session_cookie.hash());
	assert!(!old.opens(&after));
	assert!(fresh.opens(&after));
	assert!(
		h.stores
			.queries
			.valid_sessions_of_cookies(&[old], h.now())
			.await
			.unwrap()
			.is_empty()
	);
	assert_eq!(
		h.stores
			.queries
			.valid_sessions_of_cookies(std::slice::from_ref(&fresh), h.now())
			.await
			.unwrap()
			.len(),
		1
	);

	// the result for `authorization` carries the original auth_time
	let delivered = h.delivered(&ctx.request_id);
	let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("one result, got {delivered:?}");
	};
	assert_eq!(
		(result.sid.clone(), result.acr, result.auth_time),
		(sid, Acr::Mfa, at(0))
	);

	// afterwards the new cookie alone gives SSO for a request that asks mfa
	h.store_cookie(&browser, fresh);
	let again = h.request_with("req-after", |request| request.acr_values = vec![Acr::Mfa]);
	assert_eq!(
		h.flow.resolve(&again, &h.cookies(&browser)).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	let delivered = h.delivered(&again);
	let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("one result, got {delivered:?}");
	};
	assert_eq!((result.acr, result.auth_time), (Acr::Mfa, at(0)));
}

// FR-092, FR-033, FR-070: a wrong code authenticates nothing and counts
async fn a_failed_step_up_changes_nothing_and_counts_as_a_failure(h: FlowHarness) {
	let browser = browser();
	let (sid, ctx) = step_up_started(&h, &browser, MIN).await;
	let before = session_of(&h, &sid).await;
	assert_eq!(
		h.second_factor
			.verify(
				&ctx,
				SecondFactorKind::Totp,
				&code(&wrong_code_for(TOTP_CODE))
			)
			.await
			.unwrap_err(),
		StepError::InvalidCode
	);
	let after = session_of(&h, &sid).await;
	assert_eq!(after.acr(), Acr::Pwd);
	assert_eq!(after.cookie_hash(), before.cookie_hash());
	assert!(h.delivered(&ctx.request_id).is_empty());
	assert_eq!(
		failures(&h, ANA).await,
		1,
		"the failure counts for the pair"
	);
	// the same handle still serves with the right code
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the handle stays alive after a wrong code");
	assert_eq!(session_of(&h, &sid).await.acr(), Acr::Mfa);
}

// FR-092: the handle opens nothing outside its request and browser, and only
// once
async fn the_step_up_handle_is_bound_and_single_use(h: FlowHarness) {
	let browser = browser();
	let (sid, ctx) = step_up_started(&h, &browser, MIN).await;
	let other_request = h.request("req-other", "");
	let other_browser = self::browser();
	let stranger = harness_handle(&h, &ctx, Some(&other_request), None, Some(&other_browser)).await;
	for (what, step) in [
		("another request", &stranger.0),
		("another browser", &stranger.1),
		("an unknown handle", &stranger.2),
	] {
		assert_eq!(
			h.second_factor
				.verify(step, SecondFactorKind::Totp, &code(TOTP_CODE))
				.await
				.unwrap_err(),
			StepError::PendingInvalid,
			"{what}"
		);
	}
	assert_eq!(session_of(&h, &sid).await.acr(), Acr::Pwd);
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("the holder steps up");
	let rotated = session_of(&h, &sid).await.cookie_hash().clone();
	assert_eq!(
		h.second_factor
			.verify(&ctx, SecondFactorKind::BackupCode, &code("respaldo-01"))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(h.delivered(&ctx.request_id).len(), 1, "no second result");
	assert_eq!(
		session_of(&h, &sid).await.cookie_hash(),
		&rotated,
		"the cookie did not rotate again"
	);
}

// FR-092: only a valid `pwd` session is stepped up
async fn a_step_up_is_refused_for_a_closed_expired_or_already_mfa_session(h: FlowHarness) {
	// closed after the handle was issued
	let closed_browser = browser();
	let (closed_sid, closed_ctx) = step_up_started(&h, &closed_browser, MIN).await;
	{
		let mut tx = h.stores.uow.begin().await.unwrap();
		let mut session = tx
			.sessions()
			.find_by_id(&closed_sid)
			.await
			.unwrap()
			.unwrap();
		session.close(CloseCause::Logout, h.now()).unwrap();
		tx.sessions().save(&session).await.unwrap();
		tx.commit().await.unwrap();
	}
	assert_eq!(
		h.second_factor
			.verify(&closed_ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(session_of(&h, &closed_sid).await.acr(), Acr::Pwd);
	assert!(h.delivered(&closed_ctx.request_id).is_empty());

	// expired (idle 30 min) while the handle (10 min) still lives
	h.identity.set_factors(ANA, &[]);
	let expired_browser = browser();
	let (expired_sid, expired_ctx) = step_up_started(&h, &expired_browser, 25 * MIN).await;
	h.advance(6 * MIN);
	assert_eq!(
		h.second_factor
			.verify(&expired_ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(session_of(&h, &expired_sid).await.acr(), Acr::Pwd);
	assert!(h.delivered(&expired_ctx.request_id).is_empty());

	// already mfa: not stepped up again (doubt: the SPEC only describes pwd)
	h.identity.set_factors(ANA, &[]);
	let mfa_browser = browser();
	let (mfa_sid, mfa_ctx) = step_up_started(&h, &mfa_browser, MIN).await;
	{
		let mut tx = h.stores.uow.begin().await.unwrap();
		let mut session = tx.sessions().find_by_id(&mfa_sid).await.unwrap().unwrap();
		session
			.reauthenticate(
				Reauthentication {
					cookie_hash: SessionCookie::generate().unwrap().hash(),
					acr: Acr::Mfa,
					remember: false,
					context: RequestContext::none(),
				},
				h.now(),
			)
			.unwrap();
		tx.sessions().save(&session).await.unwrap();
		tx.commit().await.unwrap();
	}
	let reauthenticated = session_of(&h, &mfa_sid).await;
	assert_eq!(
		h.second_factor
			.verify(&mfa_ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	let after = session_of(&h, &mfa_sid).await;
	assert_eq!(after.cookie_hash(), reauthenticated.cookie_hash());
	assert_eq!(after.auth_time(), reauthenticated.auth_time());
}

// FR-092, FR-047: the other sessions of the browser are not touched
async fn a_step_up_only_touches_the_session_it_was_started_for(h: FlowHarness) {
	let browser = browser();
	let luis_sid = h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	let luis_before = session_of(&h, &luis_sid).await;
	let (ana_sid, ctx) = step_up_started(&h, &browser, MIN).await;
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	let luis = session_of(&h, &luis_sid).await;
	assert_eq!(luis.acr(), Acr::Pwd);
	assert_eq!(luis.cookie_hash(), luis_before.cookie_hash());
	assert_eq!(luis.slot(), luis_before.slot());
	assert_ne!(session_of(&h, &ana_sid).await.slot(), luis.slot());
	assert_eq!(valid_sessions(&h, &browser).await, 2);
}

// FR-092: even a tampered pending login (a session of another account) steps
// nothing up
async fn a_step_up_handle_of_a_session_of_another_account_is_refused(h: FlowHarness) {
	let browser = browser();
	let luis_sid = h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	let (ana_sid, ctx) = step_up_started(&h, &browser, MIN).await;
	// the pending login now points at LUIS's session
	let handle = PendingLoginHandle::generate().unwrap();
	{
		let mut tx = h.stores.uow.begin().await.unwrap();
		let original = tx
			.pending_logins()
			.find(&ctx.handle.hash())
			.await
			.unwrap()
			.unwrap();
		tx.pending_logins()
			.save(&PendingLogin::begin(
				NewPendingLogin {
					hash: handle.hash(),
					request_id: original.request_id().to_owned(),
					sub: original.sub().clone(),
					identifier: original.identifier().clone(),
					browser: original.browser().clone(),
					remember: original.remember(),
					close_session: None,
					step: PendingStep::SecondFactor,
					step_up: Some(luis_sid.clone()),
				},
				h.now(),
			))
			.await
			.unwrap();
		tx.commit().await.unwrap();
	}
	let forged = h.step(&ctx.request_id, &handle, &browser);
	assert_eq!(
		h.second_factor
			.verify(&forged, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
	assert_eq!(session_of(&h, &luis_sid).await.acr(), Acr::Pwd);
	assert_eq!(session_of(&h, &ana_sid).await.acr(), Acr::Pwd);
}

// --- single use of the handle under concurrency ---

fn outcome_counts<T: std::fmt::Debug>(results: &[Result<T, StepError>]) -> (usize, usize) {
	let ok = results.iter().filter(|result| result.is_ok()).count();
	let stale = results
		.iter()
		.filter(|result| matches!(result, Err(StepError::PendingInvalid)))
		.count();
	(ok, stale)
}

// Two verifications of the same handle both pass the load and the factor
// check (they wait for each other inside the factor check); only the one that
// deletes the pending login authenticates
async fn two_verifications_of_the_same_handle_authenticate_once(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	h.identity.meet_at_totp(2);
	let totp = code(TOTP_CODE);
	let (first, second) = tokio::join!(
		h.second_factor.verify(&ctx, SecondFactorKind::Totp, &totp),
		h.second_factor.verify(&ctx, SecondFactorKind::Totp, &totp),
	);
	assert_eq!(
		h.identity.factor_calls(),
		2,
		"both reached the factor check"
	);
	assert_eq!(outcome_counts(&[first, second]), (1, 1));
	assert_eq!(h.delivered(&ctx.request_id).len(), 1, "one result only");
	assert_eq!(valid_sessions(&h, &browser).await, 1);
}

// The same for the step-up. The second one is also stopped by the session
// being `mfa` already, so this checks the observable guarantee, not the delete
async fn two_verifications_of_the_same_step_up_handle_step_up_once(h: FlowHarness) {
	let browser = browser();
	let (sid, ctx) = step_up_started(&h, &browser, MIN).await;
	h.identity.meet_at_totp(2);
	let totp = code(TOTP_CODE);
	let (first, second) = tokio::join!(
		h.second_factor.verify(&ctx, SecondFactorKind::Totp, &totp),
		h.second_factor.verify(&ctx, SecondFactorKind::Totp, &totp),
	);
	assert_eq!(h.identity.factor_calls(), 2);
	let results = [first, second];
	assert_eq!(outcome_counts(&results), (1, 1));
	let winner = results
		.iter()
		.find_map(|result| result.as_ref().ok())
		.expect("one step-up wins");
	assert_eq!(h.delivered(&ctx.request_id).len(), 1);
	let after = session_of(&h, &sid).await;
	assert_eq!(after.acr(), Acr::Mfa);
	assert!(
		SlotCookie::new(winner.slot, winner.session_cookie.hash()).opens(&after),
		"the cookie of the winner is the live one"
	);
}

// Decision 17: the login that completes the second factor does not take the
// slot of a session cookie the request presents, even with a new browser id
async fn a_second_factor_login_does_not_take_a_presented_slot(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let first = browser();
	let ana_sid = h.sign_in(ANA, ANA_PASSWORD, &first).await;
	let lost = browser();
	h.copy_cookies(&first, &lost);
	let ctx = pending(&h, &lost).await;
	assert_eq!(
		ctx.session_cookies.len(),
		1,
		"the browser presents its cookie"
	);
	let completed = h
		.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	assert_eq!(
		completed.slot.index(),
		1,
		"slot 0 is taken by a presented cookie"
	);
	let ana = session_of(&h, &ana_sid).await;
	assert!(ana.is_valid_at(h.now()));
	assert!(
		ctx.session_cookies[0].opens(&ana),
		"its cookie still opens it"
	);
}

// NFR-007
async fn nothing_secret_reaches_a_debug_representation(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	let browser = browser();
	let ctx = pending(&h, &browser).await;
	send(&h, &ctx).await.unwrap();
	let mailed = h.last_code(EVA);
	let completed = h
		.second_factor
		.verify(&ctx, SecondFactorKind::EmailCode, &code(&mailed))
		.await
		.unwrap();
	let shown = format!("{ctx:?} {completed:?}");
	for secret in [
		ctx.handle.expose(),
		completed.session_cookie.expose(),
		mailed.as_str(),
	] {
		assert!(!shown.contains(secret), "{shown}");
	}
	let error = StepError::InvalidCode;
	assert!(!format!("{error:?}").contains(&mailed));
}
