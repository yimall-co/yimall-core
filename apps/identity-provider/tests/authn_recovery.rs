//! Password recovery (US-009: FR-032, FR-059 to FR-069, FR-091, BR-008,
//! BR-010, BR-012, BR-013, BR-027, BR-028, BR-029): the real use cases over
//! memory and, with `TEST_DATABASE_URL`, over PostgreSQL, with a manual clock,
//! the provisional in-memory `authorization`, a fake `identity-and-accounts`
//! and a fake leaked-password API. The HTTP surface is in
//! `authn_recovery_http.rs`; the adapter of the API in `authn_leaked_probe.rs`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend};
use harness::{
	ANA, ANA_PASSWORD, FakeState, FlowHarness, IP, LUIS, LUIS_PASSWORD, ProbeMode, T0, TOTP_CODE,
};
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, EmailContent, FactorKind, PasswordPolicyRule, PendingRequestId,
	Transaction, UnitOfWork,
};
use identity_provider::authentication::application::{
	CodeCommand, PasswordCommand, Recovered, RecoveryContext, RecoveryContinuation, RecoveryError,
	RecoveryRequest, RecoveryStarted, RecoveryStep, SecondFactorKind, StepError,
};
use identity_provider::authentication::domain::{
	Acr, AttemptKey, BrowserId, CloseCause, CodeHash, CodePurpose, EmailCode, EmailCodeRepository,
	KnownBrowserRepository, LoginAttemptRepository, PendingLoginRepository, RecoveryHandle,
	RecoveryRepository, RequestContext, SecretText, SessionId, SessionRepository, SlotCookie,
	SourceIp, Subject,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};

const MIN: i64 = 60;
const EVA: &str = "eva@yimall.co";
const EVA_PASSWORD: &str = "Ruta#2026x";
const NEW_PASSWORD: &str = "Camion#2027";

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
	an_eligible_account_gets_a_six_digit_recovery_code,
	unknown_ineligible_and_eligible_accounts_get_the_same_answer,
	the_send_limit_is_not_revealed_and_sends_nothing,
	the_send_limit_is_shared_with_the_other_purposes,
	a_mail_failure_is_not_revealed_and_leaves_no_valid_code,
	a_slow_mail_provider_does_not_tell_which_accounts_exist,
	a_password_recovery_discards_the_logins_halfway,
	a_password_change_discards_the_recoveries_halfway,
	the_first_step_needs_a_live_request_and_a_reachable_identity,
	the_right_code_opens_the_recovery_at_the_new_password,
	the_right_code_of_an_account_with_a_factor_asks_the_second_factor,
	wrong_unknown_and_ineligible_codes_fail_alike_and_count,
	a_recovery_code_dies_at_its_fifth_wrong_attempt,
	a_recovery_code_is_valid_until_the_tenth_minute,
	a_code_of_another_purpose_is_not_a_recovery_code,
	a_blocked_pair_is_rejected_before_any_code_is_checked,
	the_password_is_not_asked_before_the_second_factor,
	every_second_factor_kind_raises_the_acr_of_the_new_session,
	the_email_second_factor_is_a_new_code_and_both_are_required,
	a_wrong_second_factor_counts_and_keeps_the_recovery,
	an_email_second_factor_needs_the_email_factor_and_a_working_mailer,
	a_password_that_breaks_the_policy_lists_every_rule_and_keeps_the_recovery,
	a_leaked_password_of_the_api_is_rejected_without_reaching_identity,
	a_missing_or_late_api_falls_back_to_the_local_list,
	a_password_is_checked_by_the_api_and_by_the_local_list,
	a_valid_password_is_saved_through_identity,
	the_sessions_of_the_account_close_and_a_new_one_opens,
	the_new_session_has_the_acr_of_the_verified_factors,
	an_expired_request_keeps_the_session_and_returns_no_result,
	the_handle_is_bound_and_single_use,
	two_changes_with_one_handle_change_once,
	a_refused_change_releases_the_handle_and_a_silent_one_keeps_it_claimed,
	a_disabled_account_cannot_finish_the_recovery,
	an_account_deactivated_after_the_check_is_refused_by_the_owner,
	a_deactivated_account_found_by_a_stale_lookup_gets_no_code,
	the_browser_limit_stops_the_recovery_before_the_password_changes,
	a_failed_closing_is_tried_again_once,
	a_closing_that_keeps_failing_is_reported_and_leaves_the_claim,
	nothing_secret_reaches_a_debug_representation,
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

fn context(ip: &str) -> RequestContext {
	RequestContext::none()
		.with_ip(SourceIp::new(ip.parse().expect("ip")))
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

fn next() -> usize {
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	NEXT.fetch_add(1, Ordering::SeqCst)
}

fn eva(h: &FlowHarness, factors: &[FactorKind]) -> Subject {
	let sub = h.identity.add(EVA, EVA_PASSWORD, FakeState::Active, false);
	h.identity.set_factors(EVA, factors);
	sub
}

fn new_request(h: &FlowHarness) -> PendingRequestId {
	h.request(&format!("req-{}", next()), "")
}

async fn ask(h: &FlowHarness, request: &PendingRequestId, who: &str) -> Result<(), RecoveryError> {
	h.recovery
		.request_code(RecoveryRequest {
			request_id: request.clone(),
			identifier: who.to_owned(),
			context: context(IP),
		})
		.await?;
	h.recovery.finish_deliveries().await;
	Ok(())
}

fn verify_command(
	request: &PendingRequestId,
	who: &str,
	raw: &str,
	browser: &BrowserId,
	ip: &str,
) -> CodeCommand {
	CodeCommand {
		request_id: request.clone(),
		identifier: who.to_owned(),
		code: code(raw),
		browser: browser.hash(),
		context: context(ip),
	}
}

async fn verify(
	h: &FlowHarness,
	request: &PendingRequestId,
	who: &str,
	raw: &str,
	browser: &BrowserId,
) -> Result<RecoveryStarted, RecoveryError> {
	h.recovery
		.verify_code(verify_command(request, who, raw, browser, IP))
		.await
}

/// Asks the code of `who` and sends it back: the recovery in progress.
async fn start(
	h: &FlowHarness,
	request: &PendingRequestId,
	who: &str,
	browser: &BrowserId,
) -> RecoveryStarted {
	ask(h, request, who).await.expect("code requested");
	let raw = h.last_code(who);
	verify(h, request, who, &raw, browser)
		.await
		.expect("the code is right")
}

fn step(
	h: &FlowHarness,
	request: &PendingRequestId,
	started: &RecoveryStarted,
	browser: &BrowserId,
) -> RecoveryContext {
	h.recovery_step(request, &started.handle, browser)
}

fn password(raw: &str) -> PasswordCommand {
	PasswordCommand {
		password: code(raw),
		close_session: None,
	}
}

async fn open_sessions_of(h: &FlowHarness, sub: &Subject) -> usize {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.sessions()
		.open_of_subject(sub)
		.await
		.expect("sessions")
		.len()
}

async fn failures(h: &FlowHarness, identifier: &str) -> usize {
	let key = AttemptKey::of(identifier, SourceIp::new(IP.parse().unwrap()));
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.count_failures_after(&key, at(-1))
		.await
		.expect("count")
}

fn recovery_mails(h: &FlowHarness, email: &str) -> usize {
	h.mail
		.sent()
		.into_iter()
		.filter(|m| m.recipient.as_str() == email)
		.filter(|m| {
			matches!(
				&m.content,
				EmailContent::OneTimeCode {
					purpose: CodePurpose::Recovery,
					..
				}
			)
		})
		.count()
}

fn all_mails(h: &FlowHarness) -> usize {
	h.mail.sent().len()
}

fn purposes_of(h: &FlowHarness, email: &str) -> Vec<CodePurpose> {
	h.mail
		.sent()
		.into_iter()
		.filter(|m| m.recipient.as_str() == email)
		.filter_map(|m| match m.content {
			EmailContent::OneTimeCode { purpose, .. } => Some(purpose),
			EmailContent::SecurityNotice(_) => None,
		})
		.collect()
}

/// A recovery at the new password for `who` (no factor), plus its context.
async fn at_new_password(
	h: &FlowHarness,
	who: &str,
	browser: &BrowserId,
) -> (PendingRequestId, RecoveryContext) {
	let request = new_request(h);
	let started = start(h, &request, who, browser).await;
	assert_eq!(started.next, RecoveryStep::NewPassword);
	let ctx = step(h, &request, &started, browser);
	(request, ctx)
}

// --- FR-059, FR-032 ---

// FR-059, BR-008, FR-030: a code of 6 digits to the address, only as a hash
async fn an_eligible_account_gets_a_six_digit_recovery_code(h: FlowHarness) {
	let request = new_request(&h);
	ask(&h, &request, ANA).await.expect("same message");
	let codes = h.mailed_codes(ANA);
	assert_eq!(codes.len(), 1);
	assert!(codes[0].len() == 6 && codes[0].bytes().all(|b| b.is_ascii_digit()));
	assert_eq!(purposes_of(&h, ANA), vec![CodePurpose::Recovery]);
	// only the hash is stored (section 12)
	let mut tx = h.stores.uow.begin().await.unwrap();
	let stored = tx
		.email_codes()
		.find(&h.sub(ANA))
		.await
		.unwrap()
		.expect("a live code");
	assert!(!stored.hash().as_str().contains(&codes[0]));
	assert_eq!(stored.purpose(), CodePurpose::Recovery);
}

// FR-059, BR-012: the same answer exists or not, active or not; one hash is
// paid in every case so the work has the same shape
async fn unknown_ineligible_and_eligible_accounts_get_the_same_answer(h: FlowHarness) {
	h.identity
		.add("baja@yimall.co", "Camion#2026", FakeState::Inactive, false);
	h.identity.add(
		"pendiente@yimall.co",
		"Camion#2026",
		FakeState::Pending,
		false,
	);
	let request = new_request(&h);
	let mut paid = Vec::new();
	for who in [
		"nadie@yimall.co",
		"baja@yimall.co",
		"pendiente@yimall.co",
		"",
		"   ",
		"no-es-un-correo",
		ANA,
	] {
		let before = h.code_hasher.hashes.load(Ordering::SeqCst);
		assert_eq!(ask(&h, &request, who).await, Ok(()), "{who:?}");
		paid.push(h.code_hasher.hashes.load(Ordering::SeqCst) - before);
	}
	assert!(paid.iter().all(|n| *n == 1), "{paid:?}");
	// a mail only for the account that exists and is active (FR-059)
	assert_eq!(all_mails(&h), 1);
	assert_eq!(recovery_mails(&h, ANA), 1);
}

// FR-032, FR-059: 3 codes in 15 minutes and the 4th request looks like any
// other: no mail, no waiting time
async fn the_send_limit_is_not_revealed_and_sends_nothing(h: FlowHarness) {
	let request = new_request(&h);
	for _ in 0..3 {
		ask(&h, &request, ANA).await.unwrap();
		h.advance(MIN);
	}
	assert_eq!(recovery_mails(&h, ANA), 3);
	let before = h.code_hasher.hashes.load(Ordering::SeqCst);
	assert_eq!(ask(&h, &request, ANA).await, Ok(()));
	assert_eq!(recovery_mails(&h, ANA), 3, "the 4th must not send");
	assert_eq!(
		h.code_hasher.hashes.load(Ordering::SeqCst) - before,
		1,
		"the refused send pays the same work"
	);
	// the window moves: the first send leaves it after 15 minutes
	h.advance(13 * MIN);
	let request = new_request(&h);
	assert_eq!(ask(&h, &request, ANA).await, Ok(()));
	assert_eq!(recovery_mails(&h, ANA), 4);
}

// BR-008, BR-029: the limit is one per account for every purpose
async fn the_send_limit_is_shared_with_the_other_purposes(h: FlowHarness) {
	let sub = h.sub(ANA);
	{
		let mut tx = h.stores.uow.begin().await.unwrap();
		for offset in [0, 1, 2] {
			tx.email_codes()
				.record_send(&sub, at(offset))
				.await
				.unwrap();
		}
		tx.commit().await.unwrap();
	}
	let request = new_request(&h);
	assert_eq!(ask(&h, &request, ANA).await, Ok(()));
	assert_eq!(recovery_mails(&h, ANA), 0);
	// another account is independent
	assert_eq!(ask(&h, &request, LUIS).await, Ok(()));
	assert_eq!(recovery_mails(&h, LUIS), 1);
}

// FR-059, BR-012: the answer does not wait for the email provider, whose delay
// would tell an account that exists from one that does not
async fn a_slow_mail_provider_does_not_tell_which_accounts_exist(h: FlowHarness) {
	h.mail_delay.store(1_500, Ordering::SeqCst);
	for who in [ANA, "nadie@yimall.co"] {
		let request = new_request(&h);
		let started = std::time::Instant::now();
		let request = RecoveryRequest {
			request_id: request,
			identifier: who.to_owned(),
			context: context(IP),
		};
		assert_eq!(h.recovery.request_code(request).await, Ok(()));
		assert!(
			started.elapsed() < Duration::from_millis(1_000),
			"{who}: {:?}",
			started.elapsed()
		);
	}
	// the one that exists gets its mail all the same
	h.recovery.finish_deliveries().await;
	assert_eq!((recovery_mails(&h, ANA), all_mails(&h)), (1, 1));
}

// BR-013: who had passed the old password cannot finish with the second factor
async fn a_password_recovery_discards_the_logins_halfway(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let (attacker, victim) = (browser(), browser());
	let halfway = new_request(&h);
	let handle = h
		.password_step(&halfway, EVA, EVA_PASSWORD, &attacker)
		.await;
	let login = h.step(&halfway, &handle, &attacker);

	let request = new_request(&h);
	ask(&h, &request, EVA).await.unwrap();
	let raw = h.last_code(EVA);
	let started = verify(&h, &request, EVA, &raw, &victim).await.unwrap();
	let ctx = h.recovery_step(&request, &started.handle, &victim);
	h.recovery
		.verify_second_factor(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.unwrap();
	h.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();

	assert_eq!(
		h.second_factor
			.verify(&login, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		StepError::PendingInvalid
	);
}

// The owner changed the password meanwhile: a recovery that already passed its
// code does not replace it
async fn a_password_change_discards_the_recoveries_halfway(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let raw = h.last_code(ANA);
	let started = verify(&h, &request, ANA, &raw, &browser).await.unwrap();
	h.advance(1);
	h.identity.password_changed(ANA, h.now());
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	assert!(matches!(
		h.recovery.set_password(&ctx, password(NEW_PASSWORD)).await,
		Err(RecoveryError::RecoveryInvalid)
	));
	assert!(h.identity.set_calls().is_empty());
}

// FR-059, FR-039: a refused mail looks like a sent one, and the code that never
// reached the user is not left valid
async fn a_mail_failure_is_not_revealed_and_leaves_no_valid_code(h: FlowHarness) {
	h.fail_mail.store(true, Ordering::SeqCst);
	let request = new_request(&h);
	assert_eq!(ask(&h, &request, ANA).await, Ok(()));
	h.fail_mail.store(false, Ordering::SeqCst);
	assert_eq!(recovery_mails(&h, ANA), 0);
	let mut tx = h.stores.uow.begin().await.unwrap();
	assert!(tx.email_codes().find(&h.sub(ANA)).await.unwrap().is_none());
}

// FR-002, FR-089: the request must exist and the owner must answer
async fn the_first_step_needs_a_live_request_and_a_reachable_identity(h: FlowHarness) {
	let gone = PendingRequestId::parse("req-gone").unwrap();
	assert_eq!(
		ask(&h, &gone, ANA).await,
		Err(RecoveryError::RequestNotFound)
	);
	assert_eq!(all_mails(&h), 0);
	let request = new_request(&h);
	h.identity.set_down(true);
	assert_eq!(
		ask(&h, &request, ANA).await,
		Err(RecoveryError::Unavailable)
	);
	assert_eq!(all_mails(&h), 0);
}

// --- FR-059, FR-060, FR-070 ---

// FR-061: without factor the password comes right after the code; the code is
// single use (FR-033)
async fn the_right_code_opens_the_recovery_at_the_new_password(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let raw = h.last_code(ANA);
	let started = verify(&h, &request, ANA, &raw, &browser).await.unwrap();
	assert_eq!(started.next, RecoveryStep::NewPassword);
	// the code was used up
	assert_eq!(
		verify(&h, &request, ANA, &raw, &browser).await.unwrap_err(),
		RecoveryError::InvalidCode
	);
	// nothing was changed yet
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);
	assert!(h.identity.set_calls().is_empty());
}

// FR-060: with a factor, the second factor is asked before the password
async fn the_right_code_of_an_account_with_a_factor_asks_the_second_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let request = new_request(&h);
	let started = start(&h, &request, EVA, &browser).await;
	assert_eq!(started.next, RecoveryStep::SecondFactor);
	let ctx = step(&h, &request, &started, &browser);
	let options = h.recovery.options(&ctx).await.unwrap();
	assert_eq!(options.factors, vec![FactorKind::Totp]);
	assert!(options.backup_code);
}

// FR-059, FR-070: an unknown identifier, an account that cannot recover and a
// wrong code fail alike, and each counts for the pair
async fn wrong_unknown_and_ineligible_codes_fail_alike_and_count(h: FlowHarness) {
	h.identity
		.add("baja@yimall.co", "Camion#2026", FakeState::Inactive, false);
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	let wrong = if right == "000000" {
		"000001"
	} else {
		"000000"
	};
	for (who, raw) in [
		(ANA, wrong),
		("nadie@yimall.co", "123456"),
		("baja@yimall.co", "123456"),
		("", "123456"),
		(ANA, ""),
		("no-es-un-correo", "123456"),
	] {
		let before = h.code_hasher.hashes.load(Ordering::SeqCst);
		let verifies = h.code_hasher.verifies.load(Ordering::SeqCst);
		assert_eq!(
			verify(&h, &request, who, raw, &browser).await.unwrap_err(),
			RecoveryError::InvalidCode,
			"{who:?}"
		);
		if who != ANA {
			// the unknown ones pay what the real check pays
			assert_eq!(h.code_hasher.hashes.load(Ordering::SeqCst) - before, 1);
			assert_eq!(h.code_hasher.verifies.load(Ordering::SeqCst), verifies);
		}
	}
	assert_eq!(failures(&h, "nadie@yimall.co").await, 1);
	assert_eq!(failures(&h, "baja@yimall.co").await, 1);
	assert_eq!(failures(&h, ANA).await, 2, "wrong code and empty code");
}

// FR-034, BR-008: the fifth wrong attempt kills the code
async fn a_recovery_code_dies_at_its_fifth_wrong_attempt(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	let wrong = if right == "000000" {
		"000001"
	} else {
		"000000"
	};
	for _ in 0..4 {
		assert_eq!(
			verify(&h, &request, ANA, wrong, &browser)
				.await
				.unwrap_err(),
			RecoveryError::InvalidCode
		);
	}
	// four failures keep it alive
	let alive = verify(&h, &request, ANA, &right, &browser).await;
	assert!(alive.is_ok(), "{alive:?}");

	// a new code, five failures: dead, even the right one
	h.advance(MIN);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	let wrong = if right == "000000" {
		"000001"
	} else {
		"000000"
	};
	for _ in 0..5 {
		let _ = verify(&h, &request, ANA, wrong, &browser).await;
	}
	assert_eq!(
		verify(&h, &request, ANA, &right, &browser)
			.await
			.unwrap_err(),
		RecoveryError::InvalidCode
	);
}

// FR-033, BR-008: valid for 10 minutes
async fn a_recovery_code_is_valid_until_the_tenth_minute(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	h.advance(10 * MIN - 1);
	assert!(verify(&h, &request, ANA, &right, &browser).await.is_ok());

	h.advance(MIN);
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	h.advance(10 * MIN);
	let request = new_request(&h);
	assert_eq!(
		verify(&h, &request, ANA, &right, &browser)
			.await
			.unwrap_err(),
		RecoveryError::InvalidCode
	);
}

// section 12: a code must be presented for its own purpose
async fn a_code_of_another_purpose_is_not_a_recovery_code(h: FlowHarness) {
	let sub = h.sub(ANA);
	let hash: CodeHash = {
		use identity_provider::authentication::application::ports::CodeHasher;
		h.code_hasher.hash(&code("123456")).await.unwrap()
	};
	for purpose in [CodePurpose::SecondFactor, CodePurpose::Enrollment] {
		let mut tx = h.stores.uow.begin().await.unwrap();
		tx.email_codes()
			.save(&EmailCode::issue(
				sub.clone(),
				purpose,
				hash.clone(),
				h.now(),
			))
			.await
			.unwrap();
		tx.commit().await.unwrap();
		let request = new_request(&h);
		assert_eq!(
			verify(&h, &request, ANA, "123456", &browser())
				.await
				.unwrap_err(),
			RecoveryError::InvalidCode,
			"{purpose:?}"
		);
	}
}

// FR-071, FR-070: ten failures block the pair; a blocked pair checks nothing
async fn a_blocked_pair_is_rejected_before_any_code_is_checked(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	for _ in 0..10 {
		let _ = verify(&h, &request, "nadie@yimall.co", "123456", &browser).await;
	}
	let key_blocked = verify(&h, &request, "nadie@yimall.co", "123456", &browser).await;
	assert!(matches!(key_blocked, Err(RecoveryError::Blocked { .. })));
	// the pair of ANA is another pair
	assert!(verify(&h, &request, ANA, &right, &browser).await.is_ok());
	// ten failures for ANA from this IP block it even with the right code
	ask(&h, &request, ANA).await.unwrap();
	let right = h.last_code(ANA);
	// an empty code is a failure that does not touch the code itself
	for _ in 0..10 {
		let _ = verify(&h, &request, ANA, "", &browser).await;
	}
	let verifies = h.code_hasher.verifies.load(Ordering::SeqCst);
	let blocked = verify(&h, &request, ANA, &right, &browser).await;
	assert!(matches!(blocked, Err(RecoveryError::Blocked { .. })));
	assert_eq!(
		h.code_hasher.verifies.load(Ordering::SeqCst),
		verifies,
		"nothing is verified for a blocked pair"
	);
	// another IP is another pair
	let elsewhere = h
		.recovery
		.verify_code(verify_command(
			&request,
			ANA,
			&right,
			&browser,
			"203.0.113.99",
		))
		.await;
	assert!(elsewhere.is_ok(), "{elsewhere:?}");
}

// --- FR-060, FR-091 ---

// FR-060: the password is not asked until the second factor is verified
async fn the_password_is_not_asked_before_the_second_factor(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let request = new_request(&h);
	let started = start(&h, &request, EVA, &browser).await;
	let ctx = step(&h, &request, &started, &browser);
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
	assert!(h.identity.set_calls().is_empty());
	assert!(h.probe.seen().is_empty());
	assert_eq!(h.identity.password_of(EVA), EVA_PASSWORD);
}

// FR-060, FR-068, BR-029: TOTP and backup code verify; each raises the acr
async fn every_second_factor_kind_raises_the_acr_of_the_new_session(h: FlowHarness) {
	for (index, kind) in [SecondFactorKind::Totp, SecondFactorKind::BackupCode]
		.into_iter()
		.enumerate()
	{
		let email = format!("kind{index}@yimall.co");
		h.identity
			.add(&email, "Ruta#2026x", FakeState::Active, true);
		h.identity.set_backup_codes(&email, &["respaldo-00"]);
		let browser = browser();
		let request = new_request(&h);
		let started = start(&h, &request, &email, &browser).await;
		let ctx = step(&h, &request, &started, &browser);
		let raw = match kind {
			SecondFactorKind::BackupCode => "respaldo-00",
			_ => TOTP_CODE,
		};
		h.recovery
			.verify_second_factor(&ctx, kind, &code(raw))
			.await
			.expect("the factor is right");
		let recovered = h
			.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap();
		assert!(recovered.session.is_some());
		match h.delivered(&request).pop() {
			Some(AuthenticationOutcome::Authenticated(result)) => {
				assert_eq!(result.acr, Acr::Mfa, "{kind:?}")
			}
			other => panic!("unexpected {other:?}"),
		}
	}
}

// FR-091, BR-027: the email second factor is a NEW code (purpose
// `second_factor`) and the recovery code does not serve for it
async fn the_email_second_factor_is_a_new_code_and_both_are_required(h: FlowHarness) {
	eva(&h, &[FactorKind::Email]);
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, EVA).await.unwrap();
	let recovery_code = h.last_code(EVA);
	let started = verify(&h, &request, EVA, &recovery_code, &browser)
		.await
		.unwrap();
	assert_eq!(started.next, RecoveryStep::SecondFactor);
	let ctx = step(&h, &request, &started, &browser);

	// the recovery code alone does not open the password
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
	// and it does not serve as the second factor either
	assert_eq!(
		h.recovery
			.verify_second_factor(&ctx, SecondFactorKind::EmailCode, &code(&recovery_code))
			.await
			.unwrap_err(),
		RecoveryError::InvalidCode
	);
	h.recovery.send_second_factor_code(&ctx).await.unwrap();
	assert_eq!(
		purposes_of(&h, EVA),
		vec![CodePurpose::Recovery, CodePurpose::SecondFactor]
	);
	let second = h.last_code(EVA);
	h.recovery
		.verify_second_factor(&ctx, SecondFactorKind::EmailCode, &code(&second))
		.await
		.expect("the new code is right");
	assert!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.is_ok()
	);
}

// FR-070: a wrong factor counts for the pair; the recovery stays at its step
async fn a_wrong_second_factor_counts_and_keeps_the_recovery(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let request = new_request(&h);
	let started = start(&h, &request, EVA, &browser).await;
	let ctx = step(&h, &request, &started, &browser);
	for raw in ["000000", ""] {
		assert_eq!(
			h.recovery
				.verify_second_factor(&ctx, SecondFactorKind::Totp, &code(raw))
				.await
				.unwrap_err(),
			RecoveryError::InvalidCode
		);
	}
	assert_eq!(failures(&h, EVA).await, 2);
	h.recovery
		.verify_second_factor(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
		.await
		.expect("it stays at its step");
	// a recovery already past its second factor does not take it again
	assert_eq!(
		h.recovery
			.verify_second_factor(&ctx, SecondFactorKind::Totp, &code(TOTP_CODE))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
}

// FR-039, BR-017: no email factor, no email code; a refused mail offers the
// other factors
async fn an_email_second_factor_needs_the_email_factor_and_a_working_mailer(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp]);
	let browser = browser();
	let request = new_request(&h);
	let started = start(&h, &request, EVA, &browser).await;
	let ctx = step(&h, &request, &started, &browser);
	assert_eq!(
		h.recovery.send_second_factor_code(&ctx).await.unwrap_err(),
		RecoveryError::FactorNotAvailable
	);
	h.identity
		.set_factors(EVA, &[FactorKind::Totp, FactorKind::Email]);
	h.fail_mail.store(true, Ordering::SeqCst);
	assert_eq!(
		h.recovery.send_second_factor_code(&ctx).await.unwrap_err(),
		RecoveryError::CodeNotSent {
			factors: vec![FactorKind::Totp]
		}
	);
	h.fail_mail.store(false, Ordering::SeqCst);
}

// --- FR-061 to FR-066 ---

// FR-062: every broken rule is told and the recovery stays for another try
async fn a_password_that_breaks_the_policy_lists_every_rule_and_keeps_the_recovery(h: FlowHarness) {
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	let long = format!("Ab1#{}", "a".repeat(61));
	let cases: Vec<(String, Vec<PasswordPolicyRule>)> = vec![
		("Ab1#xyz".into(), vec![PasswordPolicyRule::Length]),
		(long, vec![PasswordPolicyRule::Length]),
		(
			"camion#2026".into(),
			vec![PasswordPolicyRule::MissingUppercase],
		),
		(
			"CAMION#2026".into(),
			vec![PasswordPolicyRule::MissingLowercase],
		),
		("Camion#ruta".into(), vec![PasswordPolicyRule::MissingDigit]),
		("Camion2026".into(), vec![PasswordPolicyRule::MissingSymbol]),
		(
			"abc".into(),
			vec![
				PasswordPolicyRule::Length,
				PasswordPolicyRule::MissingUppercase,
				PasswordPolicyRule::MissingDigit,
				PasswordPolicyRule::MissingSymbol,
			],
		),
	];
	for (raw, rules) in cases {
		assert_eq!(
			h.recovery
				.set_password(&ctx, password(&raw))
				.await
				.unwrap_err(),
			RecoveryError::PolicyViolation(rules),
			"{raw}"
		);
	}
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);
	assert!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.is_ok(),
		"the recovery stayed open"
	);
}

// FR-063, FR-064: the API says leaked: rejected before the owner is asked
async fn a_leaked_password_of_the_api_is_rejected_without_reaching_identity(h: FlowHarness) {
	h.probe.leak("Password1!");
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	assert_eq!(
		h.recovery
			.set_password(&ctx, password("Password1!"))
			.await
			.unwrap_err(),
		RecoveryError::LeakedPassword
	);
	assert_eq!(h.probe.seen(), vec!["Password1!".to_owned()]);
	assert!(h.identity.set_calls().is_empty());
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);
	// the recovery stays open
	assert!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.is_ok()
	);
}

// FR-065, BR-028: the API gives no answer (error or silence) and the local
// list, which lives in the owner, decides
async fn a_missing_or_late_api_falls_back_to_the_local_list(h: FlowHarness) {
	h.identity.leak_locally("Password1!");
	for mode in [ProbeMode::Fail, ProbeMode::Hang] {
		h.probe.set_mode(mode);
		let recovery = h.recovery_with_timeout(Duration::from_millis(150));
		let browser = browser();
		let request = new_request(&h);
		let started = start(&h, &request, ANA, &browser).await;
		let ctx = step(&h, &request, &started, &browser);
		let before = h.identity.set_calls().len();
		let started_at = std::time::Instant::now();
		assert_eq!(
			recovery
				.set_password(&ctx, password("Password1!"))
				.await
				.unwrap_err(),
			RecoveryError::LeakedPassword,
			"{mode:?}"
		);
		assert!(started_at.elapsed() < Duration::from_secs(2), "{mode:?}");
		assert_eq!(
			h.identity.set_calls().len(),
			before + 1,
			"the owner was asked: {mode:?}"
		);
		// a password the local list does not know goes through
		let recovered = recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.expect("not leaked locally");
		assert!(recovered.session.is_some());
	}
}

// BR-010: a password that the API does not reject still meets the local list
async fn a_password_is_checked_by_the_api_and_by_the_local_list(h: FlowHarness) {
	h.identity.leak_locally("Local#Only1");
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	assert_eq!(
		h.recovery
			.set_password(&ctx, password("Local#Only1"))
			.await
			.unwrap_err(),
		RecoveryError::LeakedPassword
	);
	// the API did answer (not leaked) and the owner was asked all the same
	assert_eq!(h.probe.seen(), vec!["Local#Only1".to_owned()]);
	assert_eq!(h.identity.set_calls(), vec!["Local#Only1".to_owned()]);
}

// FR-066, BR-001: the owner keeps the password
async fn a_valid_password_is_saved_through_identity(h: FlowHarness) {
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	h.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();
	assert_eq!(h.identity.set_calls(), vec![NEW_PASSWORD.to_owned()]);
	assert_eq!(h.identity.password_of(ANA), NEW_PASSWORD);
	assert_eq!(h.probe.seen(), vec![NEW_PASSWORD.to_owned()]);
}

// --- FR-067 to FR-069 ---

async fn cause_of(h: &FlowHarness, sid: &SessionId) -> Option<CloseCause> {
	let mut tx = h.stores.uow.begin().await.unwrap();
	tx.sessions()
		.find_by_id(sid)
		.await
		.unwrap()
		.and_then(|s| s.closed().map(|(_, cause)| cause))
}

// FR-067, FR-068, BR-013: every session of the account closes with
// `password_recovery`, a new one opens, the result goes to `authorization`
async fn the_sessions_of_the_account_close_and_a_new_one_opens(h: FlowHarness) {
	let (a, b) = (browser(), browser());
	let s1 = h.sign_in(ANA, ANA_PASSWORD, &a).await;
	let s2 = h.sign_in(ANA, ANA_PASSWORD, &b).await;
	let luis = h.sign_in(LUIS, LUIS_PASSWORD, &a).await;
	assert_eq!(open_sessions_of(&h, &h.sub(ANA)).await, 2);

	let (request, ctx) = at_new_password(&h, ANA, &a).await;
	let Recovered {
		session,
		continuation,
	} = h
		.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();
	assert_eq!(continuation, RecoveryContinuation::ReturnToAuthorization);
	let session = session.expect("a new session");

	assert_eq!(cause_of(&h, &s1).await, Some(CloseCause::PasswordRecovery));
	assert_eq!(cause_of(&h, &s2).await, Some(CloseCause::PasswordRecovery));
	assert_eq!(cause_of(&h, &luis).await, None, "other accounts stay");
	assert_eq!(open_sessions_of(&h, &h.sub(ANA)).await, 1);

	// FR-068: the new session, `pwd`, handed to `authorization`
	let delivered = h.delivered(&request);
	assert_eq!(delivered.len(), 1);
	let AuthenticationOutcome::Authenticated(result) = &delivered[0] else {
		panic!("unexpected {delivered:?}");
	};
	assert_eq!(result.acr, Acr::Pwd);
	assert!(result.sid != s1 && result.sid != s2);
	// the cookie opens the new session
	h.store_cookie(&a, SlotCookie::new(session.slot, session.cookie.hash()));
	let mut tx = h.stores.uow.begin().await.unwrap();
	let stored = tx
		.sessions()
		.find_by_cookie(&session.cookie.hash())
		.await
		.unwrap()
		.expect("the session");
	assert_eq!(stored.sid(), &result.sid);
	assert!(stored.closed().is_none());
}

// FR-068, BR-029: the acr reflects what was verified
async fn the_new_session_has_the_acr_of_the_verified_factors(h: FlowHarness) {
	let browser = browser();
	let (request, ctx) = at_new_password(&h, ANA, &browser).await;
	h.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();
	match h.delivered(&request).pop() {
		Some(AuthenticationOutcome::Authenticated(result)) => {
			assert_eq!(result.acr, Acr::Pwd);
			assert_eq!(result.sub, h.sub(ANA));
			assert_eq!(result.auth_time, h.now());
		}
		other => panic!("unexpected {other:?}"),
	}
}

// FR-069: the request expired while the user recovered
async fn an_expired_request_keeps_the_session_and_returns_no_result(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	// the request lives 10 minutes; the recovery starts late and ends after
	h.advance(400);
	let started = start(&h, &request, ANA, &browser).await;
	let ctx = step(&h, &request, &started, &browser);
	h.advance(250);
	let recovered = h
		.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();
	assert_eq!(
		recovered.continuation,
		RecoveryContinuation::PasswordChanged
	);
	assert!(recovered.session.is_some(), "the session stays");
	assert!(h.delivered(&request).is_empty());
	assert_eq!(open_sessions_of(&h, &h.sub(ANA)).await, 1);
	assert_eq!(h.identity.password_of(ANA), NEW_PASSWORD);
}

// section 12 and NFR-005: bound to the request and the browser, single use,
// ten minutes
async fn the_handle_is_bound_and_single_use(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	let started = start(&h, &request, ANA, &browser).await;
	let other_request = new_request(&h);
	let other_browser = self::browser();
	let strangers = [
		h.recovery_step(&other_request, &started.handle, &browser),
		h.recovery_step(&request, &started.handle, &other_browser),
		h.recovery_step(&request, &RecoveryHandle::generate().unwrap(), &browser),
	];
	for ctx in &strangers {
		assert_eq!(
			h.recovery
				.set_password(ctx, password(NEW_PASSWORD))
				.await
				.unwrap_err(),
			RecoveryError::RecoveryInvalid
		);
	}
	assert!(h.identity.set_calls().is_empty());
	let ctx = step(&h, &request, &started, &browser);
	h.recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.unwrap();
	assert_eq!(
		h.recovery
			.set_password(&ctx, password("Otra#Clave2028"))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
	assert_eq!(h.identity.set_calls().len(), 1);

	// ten minutes
	let again = start(&h, &request, ANA, &browser).await;
	let ctx = step(&h, &request, &again, &browser);
	h.advance(10 * MIN);
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
}

// Two requests with one handle: only one sets the password
async fn two_changes_with_one_handle_change_once(h: FlowHarness) {
	h.identity.set_set_delay(Duration::from_millis(150));
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	let (first, second) = tokio::join!(
		h.recovery.set_password(&ctx, password(NEW_PASSWORD)),
		h.recovery.set_password(&ctx, password("Otra#Clave2028")),
	);
	let results = [first, second];
	assert_eq!(
		results.iter().filter(|r| r.is_ok()).count(),
		1,
		"{results:?}"
	);
	assert_eq!(h.identity.set_calls().len(), 1);
}

// A refusal releases the handle; silence keeps it claimed (the password may
// have changed)
async fn a_refused_change_releases_the_handle_and_a_silent_one_keeps_it_claimed(h: FlowHarness) {
	let browser = browser();
	let (request, ctx) = at_new_password(&h, ANA, &browser).await;
	h.identity.fail_set.store(true, Ordering::SeqCst);
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::Unavailable
	);
	h.identity.fail_set.store(false, Ordering::SeqCst);
	// released: the user tries again and it works
	h.identity.set_set_delay(Duration::from_millis(400));
	let slow = h.recovery_with_timeout(Duration::from_millis(100));
	assert_eq!(
		slow.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::Unavailable
	);
	h.identity.set_set_delay(Duration::ZERO);
	// no answer in time: claimed, nobody may try again with this handle
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
	assert!(h.delivered(&request).is_empty());
}

// BR-013 and the section 13 concurrency: the account is not active any more
async fn a_disabled_account_cannot_finish_the_recovery(h: FlowHarness) {
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	h.identity.set_state(ANA, FakeState::Inactive);
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::AccountDisabled
	);
	assert!(h.identity.set_calls().is_empty());
}

// Race: the owner refuses at the very end (decision 18); the handle is freed
async fn an_account_deactivated_after_the_check_is_refused_by_the_owner(h: FlowHarness) {
	let browser = browser();
	let (_, ctx) = at_new_password(&h, ANA, &browser).await;
	h.identity.refuse_set.store(true, Ordering::SeqCst);
	assert_eq!(
		h.recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::AccountDisabled
	);
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);
	assert!(h.delivered(&ctx.request_id).is_empty());
}

// Decision 18: eligibility is checked again against the account itself; a
// lookup that is behind does not get a code sent
async fn a_deactivated_account_found_by_a_stale_lookup_gets_no_code(h: FlowHarness) {
	h.identity.set_state(ANA, FakeState::Inactive);
	h.identity.stale_lookup.store(true, Ordering::SeqCst);
	let request = new_request(&h);
	assert_eq!(ask(&h, &request, ANA).await, Ok(()));
	assert_eq!(all_mails(&h), 0);
	let browser = browser();
	assert_eq!(
		verify(&h, &request, ANA, "123456", &browser)
			.await
			.unwrap_err(),
		RecoveryError::InvalidCode
	);
}

// FR-050: no room for the new session: nothing changes until the user closes
// one of the 5
async fn the_browser_limit_stops_the_recovery_before_the_password_changes(h: FlowHarness) {
	let browser = browser();
	let mut sids = Vec::new();
	for n in 0..5 {
		let email = format!("otro{n}@yimall.co");
		let sub = h
			.identity
			.add(&email, "Camion#2026", FakeState::Active, false);
		sids.push(h.seed_session(&browser, &sub, n, false, 60, 10).await);
	}
	let request = new_request(&h);
	let started = start(&h, &request, ANA, &browser).await;
	let ctx = step(&h, &request, &started, &browser);
	let Err(RecoveryError::SessionLimitReached { sessions }) =
		h.recovery.set_password(&ctx, password(NEW_PASSWORD)).await
	else {
		panic!("the limit must stop the recovery");
	};
	assert_eq!(sessions.len(), 5);
	assert!(h.identity.set_calls().is_empty());
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);

	let recovered = h
		.recovery
		.set_password(
			&ctx,
			PasswordCommand {
				password: code(NEW_PASSWORD),
				close_session: Some(sids[0].clone()),
			},
		)
		.await
		.expect("one session was chosen to close");
	assert!(recovered.session.is_some());
	assert_eq!(cause_of(&h, &sids[0]).await, Some(CloseCause::Logout));
}

/// A storage whose commits can be made to fail on demand.
struct FlakyStorage {
	inner: Arc<dyn UnitOfWork>,
	/// Commits to let through before failing.
	skip: AtomicUsize,
	/// How many commits fail once `skip` ran out.
	fail: AtomicUsize,
}

struct FlakyTransaction<'a> {
	inner: Box<dyn Transaction + 'a>,
	fail: bool,
}

#[async_trait]
impl UnitOfWork for FlakyStorage {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let inner = self.inner.begin().await?;
		let fail = if self.skip.load(Ordering::SeqCst) > 0 {
			self.skip.fetch_sub(1, Ordering::SeqCst);
			false
		} else if self.fail.load(Ordering::SeqCst) > 0 {
			self.fail.fetch_sub(1, Ordering::SeqCst);
			true
		} else {
			false
		};
		Ok(Box::new(FlakyTransaction { inner, fail }))
	}
}

#[async_trait]
impl<'a> Transaction for FlakyTransaction<'a> {
	fn sessions(&mut self) -> &mut dyn SessionRepository {
		self.inner.sessions()
	}
	fn known_browsers(&mut self) -> &mut dyn KnownBrowserRepository {
		self.inner.known_browsers()
	}
	fn login_attempts(&mut self) -> &mut dyn LoginAttemptRepository {
		self.inner.login_attempts()
	}
	fn pending_logins(&mut self) -> &mut dyn PendingLoginRepository {
		self.inner.pending_logins()
	}
	fn recoveries(&mut self) -> &mut dyn RecoveryRepository {
		self.inner.recoveries()
	}
	fn email_codes(&mut self) -> &mut dyn EmailCodeRepository {
		self.inner.email_codes()
	}
	fn audit(&mut self) -> &mut dyn identity_provider::authentication::domain::AuditRepository {
		self.inner.audit()
	}
	fn outbox(&mut self) -> &mut dyn identity_provider::outbox::OutboxWriter {
		self.inner.outbox()
	}
	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		if self.fail {
			return Err(DomainError::unavailable("the storage rejected the commit"));
		}
		self.inner.commit().await
	}
}

// BR-013: closing the sessions is the point of the recovery; it is tried again
async fn a_failed_closing_is_tried_again_once(h: FlowHarness) {
	let (browser, other) = (browser(), browser());
	let old = h.sign_in(ANA, ANA_PASSWORD, &other).await;
	let (recovery, flaky) = flaky_over(&h);
	let request = new_request(&h);
	let started = {
		ask(&h, &request, ANA).await.unwrap();
		let raw = h.last_code(ANA);
		recovery
			.verify_code(verify_command(&request, ANA, &raw, &browser, IP))
			.await
			.unwrap()
	};
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	// let the load, the capacity check and the claim pass, fail the first
	// closing transaction
	flaky.skip.store(3, Ordering::SeqCst);
	flaky.fail.store(1, Ordering::SeqCst);
	let recovered = recovery
		.set_password(&ctx, password(NEW_PASSWORD))
		.await
		.expect("the second attempt closes");
	assert!(recovered.session.is_some());
	assert_eq!(cause_of(&h, &old).await, Some(CloseCause::PasswordRecovery));
}

async fn a_closing_that_keeps_failing_is_reported_and_leaves_the_claim(h: FlowHarness) {
	let (browser, other) = (browser(), browser());
	let old = h.sign_in(ANA, ANA_PASSWORD, &other).await;
	let (recovery, flaky) = flaky_over(&h);
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let raw = h.last_code(ANA);
	let started = recovery
		.verify_code(verify_command(&request, ANA, &raw, &browser, IP))
		.await
		.unwrap();
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	flaky.skip.store(3, Ordering::SeqCst);
	flaky.fail.store(2, Ordering::SeqCst);
	assert_eq!(
		recovery
			.set_password(&ctx, password(NEW_PASSWORD))
			.await
			.unwrap_err(),
		RecoveryError::Unavailable
	);
	// the password did change and the sessions are still open: the error says
	// so (fail closed) and the handle stays claimed
	assert_eq!(h.identity.password_of(ANA), NEW_PASSWORD);
	assert_eq!(cause_of(&h, &old).await, None);
	assert_eq!(
		recovery
			.set_password(&ctx, password("Otra#Clave2028"))
			.await
			.unwrap_err(),
		RecoveryError::RecoveryInvalid
	);
}

/// The recovery of the harness over a storage that can fail its commits.
fn flaky_over(
	h: &FlowHarness,
) -> (
	identity_provider::authentication::application::RecoveryFlow,
	Arc<FlakyStorage>,
) {
	let flaky = Arc::new(FlakyStorage {
		inner: Arc::clone(&h.stores.uow),
		skip: AtomicUsize::new(0),
		fail: AtomicUsize::new(0),
	});
	(h.recovery_over_storage(flaky.clone()), flaky)
}

// NFR-007: no secret in a Debug
async fn nothing_secret_reaches_a_debug_representation(h: FlowHarness) {
	let browser = browser();
	let request = new_request(&h);
	ask(&h, &request, ANA).await.unwrap();
	let raw = h.last_code(ANA);
	let command = verify_command(&request, ANA, &raw, &browser, IP);
	let started = h
		.recovery
		.verify_code(command.clone())
		.await
		.expect("right code");
	let ctx = step(&h, &request, &started, &browser);
	let command_password = password("Secreta#2027x");
	let shown = format!("{command:?} {started:?} {ctx:?} {command_password:?}");
	assert!(!shown.contains(&raw), "{shown}");
	assert!(!shown.contains(started.handle.expose()), "{shown}");
	assert!(!shown.contains("Secreta#2027x"), "{shown}");
	let recovered = h
		.recovery
		.set_password(&ctx, command_password)
		.await
		.unwrap();
	let shown = format!("{recovered:?}");
	let cookie = recovered.session.as_ref().unwrap();
	assert!(!shown.contains(cookie.cookie.expose()), "{shown}");
}
