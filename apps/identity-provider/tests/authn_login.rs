//! Login flow of `authentication` (US-001, US-002, US-003): the real use cases
//! over memory and, with `TEST_DATABASE_URL`, over PostgreSQL, with a manual
//! clock, the provisional in-memory `authorization` and a fake
//! `identity-and-accounts`. The lockout (US-010) is in `authn_lockout.rs`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FakeState, FlowHarness, IP, LUIS, LUIS_PASSWORD, T0};
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, AuthenticationResult, FactorKind, NoUserResult, PendingRequestId,
	PromptSet, SessionQueries, SessionView, UnitOfWork,
};
use identity_provider::authentication::application::{
	AccountChoice, ChooseError, LoginError, LoginFlow, LoginFlowPorts, LoginOutcome, NextStep,
	RequestError,
};
use identity_provider::authentication::domain::{
	Acr, BrowserId, BrowserIdHash, CloseCause, EmailAddress, Reauthentication, RequestContext,
	Session, SessionCookie, SessionCookieHash, SessionId, SessionSlot, SlotCookie, Subject,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};

const MIN: i64 = 60;
const DAY: i64 = 86_400;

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
	an_account_deactivated_during_the_login_keeps_no_session,
	an_unknown_or_expired_request_is_an_error_and_authenticates_nobody,
	an_authenticated_user_is_handed_back_to_authorization,
	cancelling_hands_back_cancelled_without_authenticating,
	prompt_none_without_a_session_returns_login_required_without_screens,
	an_unreachable_or_slow_authorization_fails_closed,
	the_only_session_of_the_browser_gives_sso_and_the_session_is_used,
	the_account_is_chosen_by_id_token_hint_then_login_hint_then_the_only_session,
	prompt_login_and_max_age_force_reauthentication,
	select_account_lists_the_sessions_and_choosing_follows_the_sso_rules,
	a_hint_without_a_session_prefills_the_login,
	prompt_none_returns_the_documented_errors,
	a_pwd_session_asked_for_mfa_steps_up_or_asks_the_password_again,
	expired_sessions_and_inactive_accounts_are_not_used_for_sso,
	prompt_create_hands_over_to_the_self_registration,
	the_create_account_link_hands_over_to_the_self_registration_with_the_request,
	returning_from_a_registration_shows_the_login_and_never_hands_over_again,
	the_password_is_checked_by_identity_and_a_session_is_created,
	wrong_unknown_pending_and_malformed_credentials_all_fail_alike,
	a_disabled_account_with_the_right_password_is_told_so,
	a_second_factor_or_enrollment_is_asked_before_any_session_exists,
	logging_in_again_in_the_same_browser_keeps_the_sid_and_rotates_the_cookie,
	two_simultaneous_logins_of_one_account_leave_one_session,
	a_sixth_account_asks_to_close_one_and_closing_frees_the_slot,
	expired_sessions_do_not_count_toward_the_limit_and_are_replaced,
	the_browser_is_known_for_90_days_and_only_credentials_renew_it,
	each_session_takes_the_first_free_slot_of_the_browser,
	the_slot_cookies_alone_give_sso_and_the_browser_cookie_never_does,
	a_lost_browser_cookie_does_not_overwrite_a_presented_slot,
	a_lost_browser_cookie_reauthenticates_the_presented_session_instead_of_duplicating_it,
	the_limit_of_five_counts_the_sessions_the_request_presents,
	a_closed_rotated_or_misplaced_slot_cookie_opens_nothing,
	a_cookie_rotated_between_the_read_and_the_use_gives_no_sso,
	an_unavailable_identity_fails_closed_without_counting_a_failure,
	the_password_never_reaches_a_debug_representation,
);

// --- helpers ---

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

fn email(raw: &str) -> EmailAddress {
	EmailAddress::parse(raw).expect("email")
}

fn result_of(outcomes: &[AuthenticationOutcome]) -> AuthenticationResult {
	match outcomes {
		[AuthenticationOutcome::Authenticated(result)] => result.clone(),
		other => panic!("expected one result with a user, got {other:?}"),
	}
}

fn no_user(outcomes: &[AuthenticationOutcome]) -> NoUserResult {
	match outcomes {
		[AuthenticationOutcome::NoUser(result)] => *result,
		other => panic!("expected one result without a user, got {other:?}"),
	}
}

async fn session(h: &FlowHarness, sid: &SessionId) -> Session {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.sessions()
		.find_by_id(sid)
		.await
		.expect("find")
		.expect("the session exists")
}

async fn valid_count(h: &FlowHarness, browser: &BrowserId) -> usize {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	let open = tx
		.sessions()
		.open_of_browser(&browser.hash())
		.await
		.expect("sessions");
	open.iter().filter(|s| s.is_valid_at(h.now())).count()
}

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

// --- US-001 ---

// FR-002
async fn an_unknown_or_expired_request_is_an_error_and_authenticates_nobody(h: FlowHarness) {
	let browser = browser();
	let unknown = PendingRequestId::parse("req-9").unwrap();
	let expired = PendingRequestId::parse("req-old").unwrap();
	h.authorization.add_request_created_at(
		identity_provider::authentication::application::ports::PendingRequest {
			id: expired.clone(),
			prompt: PromptSet::default(),
			max_age: None,
			acr_values: Vec::new(),
			login_hint: None,
			id_token_hint_sub: None,
			client_id: None,
		},
		at(-11 * MIN),
	);
	for id in [&unknown, &expired] {
		assert_eq!(
			h.flow.resolve(id, &h.cookies(&browser)).await,
			Err(RequestError::NotFound)
		);
		assert_eq!(h.flow.cancel(id).await, Err(RequestError::NotFound));
		assert_eq!(
			h.flow
				.choose_account(id, &h.cookies(&browser), AccountChoice::Other)
				.await,
			Err(ChooseError::Request(RequestError::NotFound))
		);
		assert!(matches!(
			h.login(id, ANA, ANA_PASSWORD, &browser).await,
			Err(LoginError::RequestNotFound)
		));
	}
	assert_eq!(h.identity.calls(), 0, "no credential is checked");
	assert_eq!(valid_count(&h, &browser).await, 0);
	assert!(h.delivered(&expired).is_empty());
}

// FR-003, BR-005
// FR-058, BR-014: the account leaves after its password was verified and the
// notice may already have closed what there was: nothing survives to come back
// if the account is reactivated.
async fn an_account_deactivated_during_the_login_keeps_no_session(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-1", "");
	h.identity.deactivate_after_next_read(ANA);
	assert!(matches!(
		h.login(&id, ANA, ANA_PASSWORD, &browser).await,
		Err(LoginError::AccountDisabled)
	));
	assert!(h.delivered(&id).is_empty());
	let mut tx = h.stores.uow.begin().await.unwrap();
	let open = tx.sessions().open_of_subject(&h.sub(ANA)).await.unwrap();
	assert!(open.is_empty());
}

async fn an_authenticated_user_is_handed_back_to_authorization(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-1", "");
	let outcome = h.login(&id, ANA, ANA_PASSWORD, &browser).await.unwrap();
	let LoginOutcome::Authenticated { session_cookie, .. } = outcome else {
		panic!("expected an authentication");
	};
	let result = result_of(&h.delivered(&id));
	assert_eq!(result.sub, h.sub(ANA));
	assert_eq!(result.auth_time, at(0));
	assert_eq!(result.acr, Acr::Pwd);
	assert_eq!(result.acr.amr_values(), ["pwd"]);
	// the `sid` is the one of the stored session, and it is not the cookie
	let found = h
		.stores
		.queries
		.find_valid_by_cookie(&session_cookie.hash(), h.now())
		.await
		.unwrap()
		.expect("the cookie finds the session");
	assert_eq!(found.sid, result.sid);
	assert_ne!(result.sid.as_str(), session_cookie.expose());
}

// FR-004
async fn cancelling_hands_back_cancelled_without_authenticating(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-1", "");
	assert_eq!(
		h.flow.cancel(&id).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	assert_eq!(no_user(&h.delivered(&id)), NoUserResult::Cancelled);
	assert_eq!(valid_count(&h, &browser).await, 0);
}

// FR-005
async fn prompt_none_without_a_session_returns_login_required_without_screens(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-2", "none");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	assert_eq!(no_user(&h.delivered(&id)), NoUserResult::LoginRequired);
}

// FR-090: authorization does not answer in 2 seconds
async fn an_unreachable_or_slow_authorization_fails_closed(h: FlowHarness) {
	let h = h.with_timeout(Duration::from_millis(60));
	let browser = browser();
	let id = h.request("req-1", "");
	h.authorization.set_down(true);
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Err(RequestError::Unavailable)
	);
	assert_eq!(h.flow.cancel(&id).await, Err(RequestError::Unavailable));
	assert!(matches!(
		h.login(&id, ANA, ANA_PASSWORD, &browser).await,
		Err(LoginError::Unavailable)
	));
	h.authorization.set_down(false);
	h.authorization.set_delay(Duration::from_millis(400));
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Err(RequestError::Unavailable),
		"a slow authorization counts as down"
	);
	assert_eq!(h.identity.calls(), 0);
	assert_eq!(valid_count(&h, &browser).await, 0);
}

// --- US-002 ---

// FR-006, FR-007, FR-074 (SSO does not renew), idle limit restarts
async fn the_only_session_of_the_browser_gives_sso_and_the_session_is_used(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.advance(20 * MIN);
	let id = h.request("req-sso", "");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	let result = result_of(&h.delivered(&id));
	assert_eq!(
		(result.sid.clone(), result.auth_time, result.acr),
		(sid.clone(), at(0), Acr::Pwd)
	);
	assert_eq!(result.sub, h.sub(ANA));
	// the use restarts the idle limit: 20 + 20 minutes would have expired it
	let used = session(&h, &sid).await;
	assert_eq!(used.last_seen_at(), at(20 * MIN));
	h.advance(20 * MIN);
	assert!(used.expires_at().is_after(h.now()));
	assert_eq!(valid_count(&h, &browser).await, 1, "no new session");
	// FR-074: the SSO does not renew the known-browser period
	let mut tx = h.stores.uow.begin().await.unwrap();
	let known = tx
		.known_browsers()
		.find(&h.sub(ANA), &browser.hash())
		.await
		.unwrap()
		.expect("known");
	assert_eq!(known.last_authenticated_at(), at(0));
}

// FR-006, BR-023
async fn the_account_is_chosen_by_id_token_hint_then_login_hint_then_the_only_session(
	h: FlowHarness,
) {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	let both = h.request_with("req-both", |r| {
		r.id_token_hint_sub = Some(h.sub(LUIS));
		r.login_hint = Some(ANA.to_owned());
	});
	h.flow.resolve(&both, &h.cookies(&browser)).await.unwrap();
	assert_eq!(result_of(&h.delivered(&both)).sub, h.sub(LUIS));

	let hint = h.request_with("req-hint", |r| {
		r.login_hint = Some("ANA@yimall.co".to_owned())
	});
	h.flow.resolve(&hint, &h.cookies(&browser)).await.unwrap();
	assert_eq!(result_of(&h.delivered(&hint)).sub, h.sub(ANA));

	let alone = browser_with_one(&h).await;
	let id = h.request("req-one", "");
	h.flow.resolve(&id, &h.cookies(&alone)).await.unwrap();
	assert_eq!(result_of(&h.delivered(&id)).sub, h.sub(ANA));
}

async fn browser_with_one(h: &FlowHarness) -> BrowserId {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	browser
}

// FR-008, FR-009
async fn prompt_login_and_max_age_force_reauthentication(h: FlowHarness) {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.advance(60);
	let login = h.request("req-login", "login");
	assert_eq!(
		h.flow.resolve(&login, &h.cookies(&browser)).await,
		Ok(NextStep::Login {
			prefill: Some(email(ANA))
		})
	);
	assert!(h.delivered(&login).is_empty());

	// auth_time is T0: elapsed 60 s now
	for (max_age, sso) in [(59, false), (60, true), (61, true), (0, false)] {
		let id = h.request_with(&format!("req-age-{max_age}"), |r| r.max_age = Some(max_age));
		let step = h.flow.resolve(&id, &h.cookies(&browser)).await.unwrap();
		if sso {
			assert_eq!(step, NextStep::ReturnToAuthorization, "max_age {max_age}");
			assert_eq!(h.delivered(&id).len(), 1);
		} else {
			assert_eq!(
				step,
				NextStep::Login {
					prefill: Some(email(ANA))
				},
				"max_age {max_age}"
			);
			assert!(h.delivered(&id).is_empty());
		}
	}
}

// FR-010, FR-011, FR-012, FR-013
async fn select_account_lists_the_sessions_and_choosing_follows_the_sso_rules(h: FlowHarness) {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.advance(100);
	h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	let (ana, luis) = (h.sub(ANA), h.sub(LUIS));

	// FR-011: two sessions, no hint
	let id = h.request_with("req-select", |r| r.max_age = Some(300));
	let Ok(NextStep::SelectAccount { accounts }) = h.flow.resolve(&id, &h.cookies(&browser)).await
	else {
		panic!("expected the account selection");
	};
	let listed: Vec<_> = accounts
		.iter()
		.map(|a| (a.sub.clone(), a.email.clone()))
		.collect();
	assert_eq!(
		listed,
		[(ana.clone(), email(ANA)), (luis.clone(), email(LUIS))]
	);

	// FR-012: ana authenticated 100 s ago
	assert_eq!(
		h.flow
			.choose_account(
				&id,
				&h.cookies(&browser),
				AccountChoice::Existing(ana.clone())
			)
			.await,
		Ok(NextStep::ReturnToAuthorization)
	);
	assert_eq!(result_of(&h.delivered(&id)).sub, ana);
	h.advance(250);
	let later = h.request_with("req-later", |r| r.max_age = Some(300));
	assert_eq!(
		h.flow
			.choose_account(
				&later,
				&h.cookies(&browser),
				AccountChoice::Existing(ana.clone())
			)
			.await,
		Ok(NextStep::Login {
			prefill: Some(email(ANA))
		}),
		"350 s since the authentication exceeds max_age 300"
	);

	// FR-013
	assert_eq!(
		h.flow
			.choose_account(&later, &h.cookies(&browser), AccountChoice::Other)
			.await,
		Ok(NextStep::Login { prefill: None })
	);
	// an account without a session in this browser cannot be chosen
	let stranger = identity_provider::authentication::domain::Subject::restore(
		"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2aee",
	)
	.unwrap();
	assert_eq!(
		h.flow
			.choose_account(
				&later,
				&h.cookies(&browser),
				AccountChoice::Existing(stranger)
			)
			.await,
		Err(ChooseError::NotASession)
	);

	// FR-010: a single session, prompt=select_account
	let one = browser_with_one(&h).await;
	let id = h.request("req-sa", "select_account");
	let Ok(NextStep::SelectAccount { accounts }) = h.flow.resolve(&id, &h.cookies(&one)).await
	else {
		panic!("expected the account selection");
	};
	assert_eq!(accounts.len(), 1);
}

// FR-014, FR-015, FR-016
async fn a_hint_without_a_session_prefills_the_login(h: FlowHarness) {
	let browser = browser();
	let luis = h.sub(LUIS);
	let cases = [
		(Some(LUIS), None, Some(email(LUIS))),
		(Some("%%no-es-un-correo%%"), None, None),
		(Some("+573001234567"), None, None),
		(None, Some(luis.clone()), Some(email(LUIS))),
		(
			None,
			Some(
				identity_provider::authentication::domain::Subject::restore(
					"7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2aee",
				)
				.unwrap(),
			),
			None,
		),
		(None, None, None),
	];
	for (n, (login_hint, id_token_sub, prefill)) in cases.into_iter().enumerate() {
		let id = h.request_with(&format!("req-{n}"), |r| {
			r.login_hint = login_hint.map(str::to_owned);
			r.id_token_hint_sub = id_token_sub.clone();
		});
		assert_eq!(
			h.flow.resolve(&id, &h.cookies(&browser)).await,
			Ok(NextStep::Login { prefill }),
			"case {n}"
		);
		assert!(h.delivered(&id).is_empty());
	}
}

// FR-018, FR-019, FR-020, FR-021
async fn prompt_none_returns_the_documented_errors(h: FlowHarness) {
	let none = |h: &FlowHarness, id: &str, edit: &dyn Fn(&mut _)| {
		h.request_with(id, |r| {
			r.prompt = PromptSet::parse("none");
			edit(r);
		})
	};
	let _ = &none;
	let empty = browser();
	let aged = browser();
	h.sign_in(ANA, ANA_PASSWORD, &aged).await;
	h.advance(301);
	let pair = browser();
	h.sign_in(ANA, ANA_PASSWORD, &pair).await;
	h.sign_in(LUIS, LUIS_PASSWORD, &pair).await;
	let other = browser();
	h.sign_in(LUIS, LUIS_PASSWORD, &other).await;

	let cases: [(&str, &BrowserId, NoUserResult); 5] = [
		("a", &empty, NoUserResult::LoginRequired),
		("b", &aged, NoUserResult::LoginRequired),
		("c", &other, NoUserResult::LoginRequired),
		("d", &pair, NoUserResult::AccountSelectionRequired),
		("e", &pair, NoUserResult::InteractionRequired),
	];
	for (name, browser, expected) in cases {
		let id = h.request_with(&format!("req-{name}"), |r| {
			r.prompt = PromptSet::parse("none");
			match name {
				"a" => r.login_hint = Some(ANA.to_owned()),
				"b" => r.max_age = Some(300),
				"c" => r.id_token_hint_sub = Some(h.sub(ANA)),
				"e" => {
					r.login_hint = Some(ANA.to_owned());
					r.acr_values = vec![Acr::Mfa];
				}
				_ => {}
			}
		});
		assert_eq!(
			h.flow.resolve(&id, &h.cookies(browser)).await,
			Ok(NextStep::ReturnToAuthorization),
			"{name}"
		);
		assert_eq!(no_user(&h.delivered(&id)), expected, "{name}");
	}
}

// FR-092, FR-017
async fn a_pwd_session_asked_for_mfa_steps_up_or_asks_the_password_again(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let id = h.request_with("req-mfa", |r| r.acr_values = vec![Acr::Mfa]);
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Ok(NextStep::Login {
			prefill: Some(email(ANA))
		}),
		"no factor: the password is asked again before enrolling"
	);
	h.identity.set_second_factor(ANA, true);
	h.advance(10);
	assert!(
		matches!(
			h.flow.resolve(&id, &h.cookies(&browser)).await,
			Ok(NextStep::SecondFactor { .. })
		),
		"with a factor only the second factor is asked"
	);
	assert!(h.delivered(&id).is_empty());
	let unchanged = session(&h, &sid).await;
	assert_eq!((unchanged.acr(), unchanged.auth_time()), (Acr::Pwd, at(0)));
}

// Glossary "sesión válida": not expired and the account is active
async fn expired_sessions_and_inactive_accounts_are_not_used_for_sso(h: FlowHarness) {
	let expired = browser();
	h.sign_in(ANA, ANA_PASSWORD, &expired).await;
	h.advance(31 * MIN);
	let id = h.request("req-expired", "");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&expired)).await,
		Ok(NextStep::Login { prefill: None })
	);

	let inactive = browser();
	h.sign_in(LUIS, LUIS_PASSWORD, &inactive).await;
	h.identity.set_state(LUIS, FakeState::Inactive);
	let id = h.request("req-inactive", "");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&inactive)).await,
		Ok(NextStep::Login { prefill: None })
	);
	let none = h.request("req-inactive-none", "none");
	h.flow.resolve(&none, &h.cookies(&inactive)).await.unwrap();
	assert_eq!(no_user(&h.delivered(&none)), NoUserResult::LoginRequired);
	assert!(h.delivered(&id).is_empty());
}

// FR-094
async fn prompt_create_hands_over_to_the_self_registration(h: FlowHarness) {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let id = h.request("req-create", "create");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Ok(NextStep::SelfRegistration)
	);
	assert!(h.delivered(&id).is_empty());
}

// FR-093, BR-032: the «crear cuenta» link hands over with the pending request
async fn the_create_account_link_hands_over_to_the_self_registration_with_the_request(
	h: FlowHarness,
) {
	let id = h.request("req-1", "");
	assert_eq!(
		h.flow.start_self_registration(&id).await,
		Ok(NextStep::SelfRegistration)
	);
	// handing over creates no session and hands nothing back to authorization
	assert!(h.delivered(&id).is_empty());
	let browser = browser();
	assert_eq!(valid_count(&h, &browser).await, 0);
	// the request must still exist (FR-002)
	let unknown = PendingRequestId::parse("req-9").unwrap();
	assert_eq!(
		h.flow.start_self_registration(&unknown).await,
		Err(RequestError::NotFound)
	);
	h.authorization.set_down(true);
	assert_eq!(
		h.flow.start_self_registration(&id).await,
		Err(RequestError::Unavailable)
	);
}

// FR-094, FR-095, FR-104, BR-032: prompt=create hands over with or without a
// session; the way back shows the login and does not hand over again
async fn returning_from_a_registration_shows_the_login_and_never_hands_over_again(h: FlowHarness) {
	let id = h.request("req-create", "create");
	let anonymous = browser();
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&anonymous)).await,
		Ok(NextStep::SelfRegistration)
	);
	let signed = browser();
	h.sign_in(LUIS, LUIS_PASSWORD, &signed).await;
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&signed)).await,
		Ok(NextStep::SelfRegistration)
	);
	// the way back (verified sign-up or «ya tengo cuenta»): the login of the
	// same request, whatever `prompt` says and whatever sessions the browser has
	assert_eq!(
		h.flow.return_from_self_registration(&id).await,
		Ok(NextStep::Login { prefill: None })
	);
	assert!(
		h.delivered(&id).is_empty(),
		"no session, nothing handed back"
	);
	assert_eq!(valid_count(&h, &anonymous).await, 0);
	// the request must still exist
	let unknown = PendingRequestId::parse("req-9").unwrap();
	assert_eq!(
		h.flow.return_from_self_registration(&unknown).await,
		Err(RequestError::NotFound)
	);
	// and the login of that request works: logging in is a new authentication
	let outcome = h.login(&id, ANA, ANA_PASSWORD, &anonymous).await.unwrap();
	assert!(matches!(outcome, LoginOutcome::Authenticated { .. }));
}

// --- US-003 ---

// FR-023, FR-026, FR-046, NFR-005
async fn the_password_is_checked_by_identity_and_a_session_is_created(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-1", "");
	let outcome = h.login(&id, ANA, ANA_PASSWORD, &browser).await.unwrap();
	let LoginOutcome::Authenticated {
		session_cookie,
		slot,
		new_browser,
	} = outcome
	else {
		panic!("expected an authentication");
	};
	assert_eq!(h.identity.calls(), 1);
	assert!(new_browser);
	assert_eq!(slot.index(), 0, "the first session takes the first slot");
	let sid = result_of(&h.delivered(&id)).sid;
	let stored = session(&h, &sid).await;
	assert_eq!(stored.acr(), Acr::Pwd);
	assert_eq!(stored.sub(), &h.sub(ANA));
	assert!(!stored.remember());
	assert_eq!(stored.browser(), &browser.hash());
	assert_eq!(stored.cookie_hash(), &session_cookie.hash());
	assert_eq!(
		stored.context().ip().map(|ip| ip.to_string()),
		Some(IP.to_owned())
	);
	assert!(stored.context().user_agent().is_some());
	assert!(
		h.stores
			.queries
			.is_known_browser(&h.sub(ANA), &browser.hash(), h.now())
			.await
			.unwrap()
	);
}

// FR-024, BR-012, section 13
async fn wrong_unknown_pending_and_malformed_credentials_all_fail_alike(h: FlowHarness) {
	h.identity
		.add("eva@yimall.co", "Ruta#2026x", FakeState::Pending, false);
	h.identity
		.add("luisa@yimall.co", "Ruta#2026", FakeState::Inactive, false);
	let browser = browser();
	let id = h.request("req-1", "");
	let checked = [
		("nadie@yimall.co", ANA_PASSWORD),
		(ANA, "Otra#2026"),
		("eva@yimall.co", "Ruta#2026x"),
		("luisa@yimall.co", "Otra#2026"),
		("+573001234567", ANA_PASSWORD),
	];
	for (identifier, password) in checked {
		assert!(
			matches!(
				h.login(&id, identifier, password, &browser).await,
				Err(LoginError::InvalidCredentials)
			),
			"{identifier}"
		);
	}
	assert_eq!(h.identity.calls(), checked.len());
	// empty identifier or password: a failure without asking identity
	for (identifier, password) in [
		("", ""),
		(ANA, ""),
		("", ANA_PASSWORD),
		("   ", ANA_PASSWORD),
	] {
		assert!(matches!(
			h.login(&id, identifier, password, &browser).await,
			Err(LoginError::InvalidCredentials)
		));
	}
	assert_eq!(h.identity.calls(), checked.len());
	assert_eq!(valid_count(&h, &browser).await, 0);
	assert!(h.delivered(&id).is_empty());
}

// FR-025
async fn a_disabled_account_with_the_right_password_is_told_so(h: FlowHarness) {
	h.identity
		.add("luisa@yimall.co", "Ruta#2026", FakeState::Inactive, true);
	let browser = browser();
	let id = h.request("req-1", "");
	assert!(matches!(
		h.login(&id, "luisa@yimall.co", "Ruta#2026", &browser).await,
		Err(LoginError::AccountDisabled)
	));
	assert_eq!(valid_count(&h, &browser).await, 0);
	assert!(h.delivered(&id).is_empty());
}

// FR-027, FR-028
async fn a_second_factor_or_enrollment_is_asked_before_any_session_exists(h: FlowHarness) {
	h.identity
		.add("eva@yimall.co", "Ruta#2026x", FakeState::Active, true);
	let browser = browser();
	let plain = h.request("req-plain", "");
	let mfa = h.request_with("req-mfa", |r| r.acr_values = vec![Acr::Mfa]);

	assert!(matches!(
		h.login(&plain, "eva@yimall.co", "Ruta#2026x", &browser)
			.await,
		Ok(LoginOutcome::SecondFactorRequired { .. })
	));
	assert!(matches!(
		h.login(&mfa, "eva@yimall.co", "Ruta#2026x", &browser).await,
		Ok(LoginOutcome::SecondFactorRequired { .. })
	));
	assert!(matches!(
		h.login(&mfa, ANA, ANA_PASSWORD, &browser).await,
		Ok(LoginOutcome::EnrollmentRequired { .. })
	));
	// `pwd` requested explicitly does not force an enrollment
	let pwd = h.request_with("req-pwd", |r| r.acr_values = vec![Acr::Pwd]);
	assert!(matches!(
		h.login(&pwd, ANA, ANA_PASSWORD, &browser).await,
		Ok(LoginOutcome::Authenticated { .. })
	));
	let created = valid_count(&h, &browser).await;
	assert_eq!(created, 1, "only the last login created a session");
	assert!(h.delivered(&plain).is_empty() && h.delivered(&mfa).is_empty());
}

// FR-047, decision 10, FR-074
async fn logging_in_again_in_the_same_browser_keeps_the_sid_and_rotates_the_cookie(h: FlowHarness) {
	let browser = browser();
	let first = h.request("req-1", "");
	let Ok(LoginOutcome::Authenticated {
		session_cookie: old_cookie,
		slot: old_slot,
		..
	}) = h.login(&first, ANA, ANA_PASSWORD, &browser).await
	else {
		panic!("login");
	};
	let sid = result_of(&h.delivered(&first)).sid;
	h.advance(10 * MIN);
	let second = h.request("req-2", "");
	let mut command = h.command(&second, ANA, ANA_PASSWORD, &browser, IP);
	command.remember = true;
	let Ok(LoginOutcome::Authenticated {
		session_cookie: new_cookie,
		slot: new_slot,
		new_browser,
	}) = h.flow.login(command).await
	else {
		panic!("login");
	};
	assert_eq!(new_slot, old_slot, "decision 10: the slot is kept");
	assert!(!new_browser, "the browser is known since the first login");
	let result = result_of(&h.delivered(&second));
	assert_eq!(result.sid, sid, "the sid is kept");
	assert_eq!(result.auth_time, at(10 * MIN));
	let stored = session(&h, &sid).await;
	assert_eq!(
		stored.created_at(),
		at(0),
		"the absolute life is not restarted"
	);
	assert!(stored.remember(), "the remember flag may change");
	assert_eq!(stored.cookie_hash(), &new_cookie.hash());
	assert_ne!(old_cookie.expose(), new_cookie.expose());
	assert!(
		h.stores
			.queries
			.find_valid_by_cookie(&old_cookie.hash(), h.now())
			.await
			.unwrap()
			.is_none(),
		"the rotated cookie no longer works"
	);
	assert_eq!(valid_count(&h, &browser).await, 1);
	// the credentials renewed the known-browser period
	let mut tx = h.stores.uow.begin().await.unwrap();
	let known = tx
		.known_browsers()
		.find(&h.sub(ANA), &browser.hash())
		.await
		.unwrap()
		.unwrap();
	assert_eq!(known.last_authenticated_at(), at(10 * MIN));
}

// Section 13: two tabs sign in with the same account
async fn two_simultaneous_logins_of_one_account_leave_one_session(h: FlowHarness) {
	let browser = browser();
	let (a, b) = (h.request("req-a", ""), h.request("req-b", ""));
	let (first, second) = tokio::join!(
		h.login(&a, ANA, ANA_PASSWORD, &browser),
		h.login(&b, ANA, ANA_PASSWORD, &browser)
	);
	assert!(first.is_ok() && second.is_ok());
	assert_eq!(valid_count(&h, &browser).await, 1);
	assert_eq!(
		result_of(&h.delivered(&a)).sid,
		result_of(&h.delivered(&b)).sid
	);
}

// FR-050, BR-007, decision 11
async fn a_sixth_account_asks_to_close_one_and_closing_frees_the_slot(h: FlowHarness) {
	let browser = browser();
	let mut sids = Vec::new();
	let mut emails = vec![ANA.to_owned(), LUIS.to_owned()];
	for n in 3..=6 {
		let address = format!("user{n}@yimall.co");
		h.identity
			.add(&address, "Ruta#2026", FakeState::Active, false);
		emails.push(address);
	}
	for (n, address) in emails.iter().take(5).enumerate() {
		let password = if n == 0 {
			ANA_PASSWORD
		} else if n == 1 {
			LUIS_PASSWORD
		} else {
			"Ruta#2026"
		};
		sids.push(h.sign_in(address, password, &browser).await);
		h.advance(1);
	}
	assert_eq!(valid_count(&h, &browser).await, 5);

	// the sixth: nothing is created and the user is asked to close one
	let sixth = h.request("req-6", "");
	let Err(LoginError::SessionLimitReached { sessions }) =
		h.login(&sixth, &emails[5], "Ruta#2026", &browser).await
	else {
		panic!("expected the limit");
	};
	assert_eq!(
		sessions.iter().map(|s| s.sid.clone()).collect::<Vec<_>>(),
		sids
	);
	assert_eq!(sessions[0].email.as_ref().map(|e| e.as_str()), Some(ANA));
	assert_eq!(valid_count(&h, &browser).await, 5);
	assert!(h.delivered(&sixth).is_empty());

	// a session that is not one of the 5 is not accepted
	let mut command = h.command(&sixth, &emails[5], "Ruta#2026", &browser, IP);
	command.close_session = Some(SessionId::generate().unwrap());
	assert!(matches!(
		h.flow.login(command).await,
		Err(LoginError::SessionLimitReached { .. })
	));

	// closing one frees the slot; the cause is `logout` (decision 11)
	let mut command = h.command(&sixth, &emails[5], "Ruta#2026", &browser, IP);
	command.close_session = Some(sids[0].clone());
	let Ok(LoginOutcome::Authenticated { slot, .. }) = h.flow.login(command).await else {
		panic!("closing one makes room");
	};
	assert_eq!(slot.index(), 0, "the slot of the closed session is reused");
	assert_eq!(valid_count(&h, &browser).await, 5);
	let closed = session(&h, &sids[0]).await;
	assert_eq!(closed.closed(), Some((h.now(), CloseCause::Logout)));
	assert!(!closed.is_valid_at(h.now()));

	// re-authenticating an account that already has a session never hits the limit
	let again = h.request("req-again", "");
	assert!(matches!(
		h.login(&again, LUIS, LUIS_PASSWORD, &browser).await,
		Ok(LoginOutcome::Authenticated { .. })
	));
	assert_eq!(result_of(&h.delivered(&again)).sid, sids[1]);
	assert_eq!(valid_count(&h, &browser).await, 5);
}

// BR-007: only valid sessions count; an expired one of the same account is replaced
async fn expired_sessions_do_not_count_toward_the_limit_and_are_replaced(h: FlowHarness) {
	let browser = browser();
	let mut emails = vec![ANA.to_owned(), LUIS.to_owned()];
	for n in 3..=6 {
		let address = format!("user{n}@yimall.co");
		h.identity
			.add(&address, "Ruta#2026", FakeState::Active, false);
		emails.push(address);
	}
	let first = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	for address in &emails[2..5] {
		h.sign_in(address, "Ruta#2026", &browser).await;
	}
	h.advance(31 * MIN);
	assert_eq!(valid_count(&h, &browser).await, 0, "all five expired");

	let sixth = h.request("req-6", "");
	let Ok(LoginOutcome::Authenticated { slot, .. }) =
		h.login(&sixth, &emails[5], "Ruta#2026", &browser).await
	else {
		panic!("expired sessions leave room");
	};
	assert_eq!(slot.index(), 0, "the expired ones freed every slot");
	// the expired session of the same account is closed as expired and replaced
	let again = h.request("req-again", "");
	let Ok(LoginOutcome::Authenticated { slot, .. }) =
		h.login(&again, ANA, ANA_PASSWORD, &browser).await
	else {
		panic!("login");
	};
	assert_eq!(slot.index(), 1, "the next free slot");
	let renewed = result_of(&h.delivered(&again));
	assert_ne!(
		renewed.sid, first,
		"an expired session is not re-authenticated"
	);
	let old = session(&h, &first).await;
	assert_eq!(
		old.closed().map(|(_, cause)| cause),
		Some(CloseCause::Expiration)
	);
	assert_eq!(valid_count(&h, &browser).await, 2);
}

// FR-073, FR-074, BR-016, BR-029
async fn the_browser_is_known_for_90_days_and_only_credentials_renew_it(h: FlowHarness) {
	let browser = browser();
	let counter = std::cell::Cell::new(0);
	// A pending request lives 10 minutes: each login uses a fresh one.
	let sign_in = |identifier: &'static str, password: &'static str, browser: BrowserId| {
		counter.set(counter.get() + 1);
		let id = h.request(&format!("req-{}", counter.get()), "");
		let h = &h;
		async move {
			match h.login(&id, identifier, password, &browser).await {
				Ok(LoginOutcome::Authenticated { new_browser, .. }) => new_browser,
				other => panic!("expected an authentication, got {other:?}"),
			}
		}
	};
	assert!(sign_in(ANA, ANA_PASSWORD, browser.clone()).await);
	h.advance(DAY);
	assert!(!sign_in(ANA, ANA_PASSWORD, browser.clone()).await);
	// another account in the same browser is new for that account
	assert!(sign_in(LUIS, LUIS_PASSWORD, browser.clone()).await);
	// another browser is new
	assert!(sign_in(ANA, ANA_PASSWORD, crate::browser()).await);
	// 91 days after the last credentials login the browser is forgotten
	h.advance(91 * DAY);
	assert!(sign_in(ANA, ANA_PASSWORD, browser.clone()).await);
}

// --- Slots and session cookies (BR-007, decision 12) ---

/// Closes the session as the logout of a later task will (cause `logout`).
async fn close(h: &FlowHarness, sid: &SessionId) {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	let mut stored = tx
		.sessions()
		.find_by_id(sid)
		.await
		.expect("find")
		.expect("the session exists");
	stored.close(CloseCause::Logout, h.now()).expect("close");
	tx.sessions().save(&stored).await.expect("save");
	tx.commit().await.expect("commit");
}

fn user(h: &FlowHarness, n: u8) -> String {
	let address = format!("user{n}@yimall.co");
	h.identity
		.add(&address, "Ruta#2026", FakeState::Active, false);
	address
}

async fn slot_of(h: &FlowHarness, id: &PendingRequestId, who: (&str, &str), b: &BrowserId) -> u8 {
	match h.login(id, who.0, who.1, b).await {
		Ok(LoginOutcome::Authenticated { slot, .. }) => slot.index(),
		other => panic!("expected an authentication, got {other:?}"),
	}
}

// BR-007: a new session takes the first free slot; a slot is free when the
// browser has no open valid session in it; a re-authentication keeps its slot
async fn each_session_takes_the_first_free_slot_of_the_browser(h: FlowHarness) {
	let browser = browser();
	let (user3, user4) = (user(&h, 3), user(&h, 4));
	let ana = h.request("req-1", "");
	let luis = h.request("req-2", "");
	let third = h.request("req-3", "");
	assert_eq!(slot_of(&h, &ana, (ANA, ANA_PASSWORD), &browser).await, 0);
	assert_eq!(slot_of(&h, &luis, (LUIS, LUIS_PASSWORD), &browser).await, 1);
	assert_eq!(
		slot_of(&h, &third, (&user3, "Ruta#2026"), &browser).await,
		2
	);
	assert_eq!(h.cookies(&browser).len(), 3, "one cookie per open session");
	let stored = session(&h, &result_of(&h.delivered(&luis)).sid).await;
	assert_eq!(stored.slot().index(), 1);

	// another browser starts again at the first slot
	let elsewhere = h.request("req-4", "");
	assert_eq!(
		slot_of(&h, &elsewhere, (ANA, ANA_PASSWORD), &crate::browser()).await,
		0
	);

	// the same account again keeps its slot, it does not take a new one
	let again = h.request("req-5", "");
	assert_eq!(
		slot_of(&h, &again, (LUIS, LUIS_PASSWORD), &browser).await,
		1
	);

	// a slot freed in the middle is the first one taken
	close(&h, &result_of(&h.delivered(&luis)).sid).await;
	let fourth = h.request("req-6", "");
	assert_eq!(
		slot_of(&h, &fourth, (&user4, "Ruta#2026"), &browser).await,
		1
	);
	assert_eq!(valid_count(&h, &browser).await, 3);
}

// Decision 12: the slot cookies are the credential of SSO; the browser cookie
// groups the limit and never authenticates
async fn the_slot_cookies_alone_give_sso_and_the_browser_cookie_never_does(h: FlowHarness) {
	let browser = browser();
	let ana = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let luis = h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	let held = h.cookies(&browser);
	assert_eq!(held.len(), 2);

	// both cookies: the browser chooses between two accounts
	let id = h.request("req-both", "");
	let Ok(NextStep::SelectAccount { accounts }) = h.flow.resolve(&id, &held).await else {
		panic!("two sessions ask for the account");
	};
	assert_eq!(accounts.len(), 2);

	// only the cookie of the slot of Luis: SSO as Luis
	let only_luis: Vec<_> = held
		.iter()
		.filter(|c| c.slot.index() == 1)
		.cloned()
		.collect();
	let sso = h.request("req-sso", "");
	assert_eq!(
		h.flow.resolve(&sso, &only_luis).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	let result = result_of(&h.delivered(&sso));
	assert_eq!((result.sub, result.sid), (h.sub(LUIS), luis));

	// the browser cookie alone (no slot cookie): no session is found
	let id = h.request("req-none", "");
	assert_eq!(
		h.flow.resolve(&id, &[]).await,
		Ok(NextStep::Login { prefill: None })
	);
	let silent = h.request("req-silent", "none");
	assert_eq!(
		h.flow.resolve(&silent, &[]).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	assert_eq!(no_user(&h.delivered(&silent)), NoUserResult::LoginRequired);
	assert!(h.delivered(&id).is_empty());
	// the session of Ana is still valid in storage: only the cookie is missing
	assert!(session(&h, &ana).await.is_valid_at(h.now()));
}

// Decision 17, BR-007: the browser lost its browser cookie but still presents
// the cookie of a live slot: that slot is not overwritten
async fn a_lost_browser_cookie_does_not_overwrite_a_presented_slot(h: FlowHarness) {
	let first = browser();
	let ana_sid = h.sign_in(ANA, ANA_PASSWORD, &first).await;
	let ana_cookie = h.cookies(&first)[0].clone();
	let lost = browser();
	h.copy_cookies(&first, &lost);

	let luis_sid = h.sign_in(LUIS, LUIS_PASSWORD, &lost).await;

	let luis = session(&h, &luis_sid).await;
	assert_eq!(
		luis.slot().index(),
		1,
		"slot 0 is held by a presented cookie"
	);
	assert_eq!(luis.browser(), &lost.hash());
	let ana = session(&h, &ana_sid).await;
	assert!(ana.is_valid_at(h.now()), "the live session was not touched");
	assert!(ana_cookie.opens(&ana), "its cookie still opens it");
	assert_eq!(ana.browser(), &first.hash(), "nothing was re-attached");
	assert_eq!(h.cookies(&lost).len(), 2, "two different cookie names");
	// both accounts are reachable from the browser through their cookies
	let id = h.request("req-select", "select_account");
	let Ok(NextStep::SelectAccount { accounts }) = h.flow.resolve(&id, &h.cookies(&lost)).await
	else {
		panic!("two sessions: the account selection");
	};
	assert_eq!(accounts.len(), 2);
}

// Decision 17, FR-047: the presented session of the same account is
// re-authenticated in place, never duplicated
async fn a_lost_browser_cookie_reauthenticates_the_presented_session_instead_of_duplicating_it(
	h: FlowHarness,
) {
	let first = browser();
	let ana_sid = h.sign_in(ANA, ANA_PASSWORD, &first).await;
	let old = h.cookies(&first)[0].clone();
	let created = session(&h, &ana_sid).await.created_at();
	h.advance(5 * MIN);
	let lost = browser();
	h.copy_cookies(&first, &lost);

	let request = h.request("req-again", "");
	let Ok(LoginOutcome::Authenticated { slot, .. }) =
		h.login(&request, ANA, ANA_PASSWORD, &lost).await
	else {
		panic!("the password authenticates");
	};

	assert_eq!(result_of(&h.delivered(&request)).sid, ana_sid, "same sid");
	assert_eq!(slot.index(), 0, "same slot");
	let ana = session(&h, &ana_sid).await;
	assert_eq!(ana.created_at(), created);
	assert_eq!(ana.auth_time(), at(5 * MIN), "re-authenticated");
	assert!(!old.opens(&ana), "the cookie rotated");
	assert!(h.cookies(&lost)[0].opens(&ana));
	assert_eq!(ana.browser(), &first.hash());
	let mut tx = h.stores.uow.begin().await.unwrap();
	let open = tx.sessions().open_of_subject(&h.sub(ANA)).await.unwrap();
	assert_eq!(open.len(), 1, "no second session of the account");
}

// Decision 17, BR-007, FR-050: the sessions the request presents count toward
// the 5 and can be closed to make room
async fn the_limit_of_five_counts_the_sessions_the_request_presents(h: FlowHarness) {
	let first = browser();
	let mut emails = vec![ANA.to_owned(), LUIS.to_owned()];
	for n in 3..=6 {
		let address = format!("user{n}@yimall.co");
		h.identity
			.add(&address, "Ruta#2026", FakeState::Active, false);
		emails.push(address);
	}
	let mut sids = Vec::new();
	for (n, address) in emails.iter().take(5).enumerate() {
		let password = match n {
			0 => ANA_PASSWORD,
			1 => LUIS_PASSWORD,
			_ => "Ruta#2026",
		};
		sids.push(h.sign_in(address, password, &first).await);
	}
	let lost = browser();
	h.copy_cookies(&first, &lost);
	assert_eq!(
		valid_count(&h, &lost).await,
		0,
		"the new browser id has none"
	);

	// with a factor the limit is told before a code is spent
	h.identity.set_factors(&emails[5], &[FactorKind::Totp]);
	let sixth = h.request("req-6", "");
	let Err(LoginError::SessionLimitReached { sessions }) =
		h.login(&sixth, &emails[5], "Ruta#2026", &lost).await
	else {
		panic!("the presented sessions fill the browser");
	};
	let mut listed: Vec<_> = sessions.iter().map(|s| s.sid.clone()).collect();
	let mut expected = sids.clone();
	listed.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	expected.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	assert_eq!(listed, expected);
	h.identity.set_factors(&emails[5], &[]);
	assert!(matches!(
		h.login(&sixth, &emails[5], "Ruta#2026", &lost).await,
		Err(LoginError::SessionLimitReached { .. })
	));
	assert!(h.delivered(&sixth).is_empty());

	// closing a presented one makes room, in its slot
	let mut command = h.command(&sixth, &emails[5], "Ruta#2026", &lost, IP);
	command.close_session = Some(sids[2].clone());
	let Ok(LoginOutcome::Authenticated { slot, .. }) = h.flow.login(command).await else {
		panic!("closing one makes room");
	};
	assert_eq!(slot.index(), 2);
	let closed = session(&h, &sids[2]).await;
	assert_eq!(closed.closed(), Some((h.now(), CloseCause::Logout)));
	for kept in [0, 1, 3, 4] {
		assert!(session(&h, &sids[kept]).await.is_valid_at(h.now()));
	}
}

// FR-047, FR-050, decision 12: a closed, rotated or misplaced cookie is just
// an unknown cookie
async fn a_closed_rotated_or_misplaced_slot_cookie_opens_nothing(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let first = h.cookies(&browser);
	let resolves = |cookies: Vec<SlotCookie>, n: u32| {
		let id = h.request(&format!("probe-{n}"), "none");
		let h = &h;
		async move {
			let step = h.flow.resolve(&id, &cookies).await;
			(step, h.delivered(&id))
		}
	};
	let (step, delivered) = resolves(first.clone(), 0).await;
	assert_eq!(step, Ok(NextStep::ReturnToAuthorization));
	assert_eq!(result_of(&delivered).sid, sid, "the cookie works");

	// a cookie copied into the cookie of another slot opens nothing
	let misplaced = vec![SlotCookie::new(
		SessionSlot::new(3).unwrap(),
		first[0].hash.clone(),
	)];
	let (_, delivered) = resolves(misplaced, 1).await;
	assert_eq!(no_user(&delivered), NoUserResult::LoginRequired);

	// rotation: the same account authenticates again, the old value is stale
	let again = h.request("req-again", "");
	h.login(&again, ANA, ANA_PASSWORD, &browser).await.unwrap();
	let rotated = h.cookies(&browser);
	assert_eq!(rotated.len(), 1, "the slot keeps one cookie");
	assert_eq!(rotated[0].slot, first[0].slot);
	assert_ne!(rotated[0].hash, first[0].hash);
	let (_, delivered) = resolves(first.clone(), 2).await;
	assert_eq!(no_user(&delivered), NoUserResult::LoginRequired);
	let (step, delivered) = resolves(rotated.clone(), 3).await;
	assert_eq!(step, Ok(NextStep::ReturnToAuthorization));
	assert_eq!(result_of(&delivered).sid, sid);

	// closed: the cookie the browser still holds opens nothing
	close(&h, &sid).await;
	let (_, delivered) = resolves(rotated.clone(), 4).await;
	assert_eq!(no_user(&delivered), NoUserResult::LoginRequired);

	// its slot is free: the next session takes it with a new cookie value
	let next = h.request("req-next", "");
	assert_eq!(slot_of(&h, &next, (ANA, ANA_PASSWORD), &browser).await, 0);
	let (_, delivered) = resolves(rotated, 5).await;
	assert_eq!(
		no_user(&delivered),
		NoUserResult::LoginRequired,
		"the closed session's cookie value is not reused"
	);
	let (step, _) = resolves(h.cookies(&browser), 6).await;
	assert_eq!(step, Ok(NextStep::ReturnToAuthorization));
}

/// Reads sessions through the real queries and, right after the first read,
/// rotates the cookie of every session in storage: the window between reading
/// the sessions and using one of them.
struct RotatingQueries {
	inner: Arc<dyn SessionQueries>,
	uow: Arc<dyn UnitOfWork>,
	armed: AtomicBool,
}

#[async_trait]
impl SessionQueries for RotatingQueries {
	async fn find_valid_by_cookie(
		&self,
		cookie: &SessionCookieHash,
		now: Timestamp,
	) -> Result<Option<SessionView>, DomainError> {
		self.inner.find_valid_by_cookie(cookie, now).await
	}

	async fn valid_sessions_of_cookies(
		&self,
		cookies: &[SlotCookie],
		now: Timestamp,
	) -> Result<Vec<SessionView>, DomainError> {
		let found = self.inner.valid_sessions_of_cookies(cookies, now).await?;
		if self.armed.swap(false, Ordering::SeqCst) {
			for view in &found {
				let mut tx = self.uow.begin().await?;
				tx.sessions().lock_browser(&view.browser).await?;
				let mut stored = tx
					.sessions()
					.find_by_id(&view.sid)
					.await?
					.expect("the session exists");
				stored
					.reauthenticate(
						Reauthentication {
							cookie_hash: SessionCookie::generate().expect("randomness").hash(),
							acr: Acr::Pwd,
							remember: false,
							context: RequestContext::none(),
						},
						now,
					)
					.expect("valid session");
				tx.sessions().save(&stored).await?;
				tx.commit().await?;
			}
		}
		Ok(found)
	}

	async fn is_known_browser(
		&self,
		sub: &Subject,
		browser: &BrowserIdHash,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		self.inner.is_known_browser(sub, browser, now).await
	}
}

// NFR-005, FR-047: the cookie is the credential until the session is used; if
// it rotated after the read, the stale value must not give SSO
async fn a_cookie_rotated_between_the_read_and_the_use_gives_no_sso(h: FlowHarness) {
	let browser = browser();
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let held = h.cookies(&browser);
	let rotating = Arc::new(RotatingQueries {
		inner: Arc::clone(&h.stores.queries),
		uow: Arc::clone(&h.stores.uow),
		armed: AtomicBool::new(true),
	});
	let flow = LoginFlow::new(LoginFlowPorts {
		unit_of_work: Arc::clone(&h.stores.uow),
		sessions: rotating,
		lockout: Arc::clone(&h.stores.lockout),
		pending: Arc::new(h.authorization.clone()),
		results: Arc::new(h.authorization.clone()),
		passwords: h.identity.clone(),
		directory: h.identity.clone(),
		clock: h.clock.clone(),
	});
	let id = h.request("req-race", "");
	assert_eq!(
		flow.resolve(&id, &held).await,
		Ok(NextStep::Login {
			prefill: Some(email(ANA))
		}),
		"the stale cookie falls back to the login"
	);
	assert!(h.delivered(&id).is_empty());
	let silent = h.request("req-race-silent", "none");
	assert_eq!(
		flow.resolve(&silent, &held).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	assert_eq!(no_user(&h.delivered(&silent)), NoUserResult::LoginRequired);
}

// FR-089: identity does not answer in 2 seconds; it is not a failure
async fn an_unavailable_identity_fails_closed_without_counting_a_failure(h: FlowHarness) {
	let h = h.with_timeout(Duration::from_millis(60));
	let browser = browser();
	let id = h.request("req-1", "");
	h.identity.set_down(true);
	for _ in 0..12 {
		assert!(matches!(
			h.login(&id, ANA, ANA_PASSWORD, &browser).await,
			Err(LoginError::Unavailable)
		));
	}
	h.identity.set_down(false);
	h.identity.set_delay(Duration::from_millis(400));
	assert!(matches!(
		h.login(&id, ANA, ANA_PASSWORD, &browser).await,
		Err(LoginError::Unavailable)
	));
	h.identity.set_delay(Duration::ZERO);
	assert!(
		matches!(
			h.login(&id, ANA, ANA_PASSWORD, &browser).await,
			Ok(LoginOutcome::Authenticated { .. })
		),
		"outages are not failures: the pair is not blocked"
	);
}

// NFR-007
async fn the_password_never_reaches_a_debug_representation(h: FlowHarness) {
	let browser = browser();
	let id = h.request("req-1", "");
	let command = h.command(&id, ANA, "Secreta#Unica-123", &browser, IP);
	let shown = format!("{command:?}");
	assert!(!shown.contains("Secreta#Unica-123"), "{shown}");
	assert!(shown.contains("<redacted>"));
}
