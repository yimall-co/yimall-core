//! Logout (US-007: FR-052, FR-054, FR-055, FR-056, BR-015, BR-020, BR-026)
//! over memory and, with `TEST_DATABASE_URL`, over PostgreSQL: the real use
//! cases with a manual clock, the provisional in-memory `authorization` and a
//! fake `identity-and-accounts`. The HTTP surface is in `authn_logout_http.rs`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FlowHarness, LUIS, LUIS_PASSWORD};
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, SecurityNotice,
};
use identity_provider::authentication::application::{
	LogoutError, LogoutHints, LogoutStep, NextStep,
};
use identity_provider::authentication::domain::{
	BrowserId, CloseCause, Session, SessionCookie, SessionId, SlotCookie,
};

const MIN: i64 = 60;
const HOUR: i64 = 3_600;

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
	the_confirmation_asks_to_close_the_only_session_of_the_browser,
	with_several_sessions_and_no_hint_the_user_chooses,
	a_hint_narrows_the_confirmation_to_one_session_and_an_unmatched_one_closes_nothing,
	confirming_closes_only_that_session_tells_authorization_and_deletes_it,
	after_a_logout_the_old_cookie_gives_no_sso,
	an_unreachable_authorization_does_not_keep_the_user_logged_in,
	a_forged_or_foreign_cookie_cannot_close_a_session,
	only_a_valid_session_the_browser_proves_can_be_closed,
	an_unavailable_directory_stops_the_confirmation_but_not_the_closing,
	a_logout_leaves_the_known_browser_and_the_other_sessions_alone,
	an_account_removal_closes_its_sessions_in_every_browser,
	a_password_change_closes_the_sessions_and_tells_the_person_once,
	a_late_password_change_notice_keeps_the_newer_sessions,
	a_repeated_account_removal_is_confirmed_without_another_notice,
	an_account_removal_does_not_wait_for_authorization,
);

// --- helpers ---

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

async fn stored(h: &FlowHarness, sid: &SessionId) -> Option<Session> {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.sessions().find_by_id(sid).await.expect("find")
}

fn no_hints() -> LogoutHints {
	LogoutHints::default()
}

fn confirm_of(step: LogoutStep) -> (SessionId, Option<String>) {
	match step {
		LogoutStep::Confirm(session) => (
			session.sid,
			session.email.map(|email| email.as_str().to_owned()),
		),
		other => panic!("expected a confirmation, got {other:?}"),
	}
}

fn emails_of(step: LogoutStep) -> Vec<String> {
	match step {
		LogoutStep::Select(sessions) => sessions
			.into_iter()
			.map(|s| s.email.expect("email").as_str().to_owned())
			.collect(),
		other => panic!("expected a choice, got {other:?}"),
	}
}

/// A browser with the sessions of ANA (slot 0) and LUIS (slot 1).
async fn two_accounts(h: &FlowHarness) -> (BrowserId, SessionId, SessionId) {
	let browser = browser();
	let ana = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	// one second apart: the sessions are listed oldest first
	h.advance(1);
	let luis = h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	(browser, ana, luis)
}

// --- US-008: FR-058, FR-103, BR-014 ---

async fn an_account_removal_closes_its_sessions_in_every_browser(h: FlowHarness) {
	let (_, first, luis) = two_accounts(&h).await;
	h.advance(1);
	let second = h.sign_in(ANA, ANA_PASSWORD, &browser()).await;
	h.flow
		.close_sessions_of_account(&h.sub(ANA), CloseCause::AccountRemoval, None)
		.await
		.unwrap();
	let mut told = h.authorization.closed_notices();
	told.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
	let mut expected = [
		(first.clone(), CloseCause::AccountRemoval),
		(second.clone(), CloseCause::AccountRemoval),
	];
	expected.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
	assert_eq!(told, expected);
	for sid in [&first, &second] {
		assert!(stored(&h, sid).await.is_none());
	}
	let other = stored(&h, &luis).await.expect("the other account stays");
	assert!(other.is_valid_at(h.now()));
}

// US-018: FR-101, FR-103, FR-075
async fn a_password_change_closes_the_sessions_and_tells_the_person_once(h: FlowHarness) {
	let (_, first, luis) = two_accounts(&h).await;
	for _ in 0..2 {
		h.noticing_flow
			.close_sessions_of_account(&h.sub(ANA), CloseCause::PasswordChange, Some(h.now()))
			.await
			.unwrap();
	}
	assert_eq!(
		h.authorization.closed_notices(),
		[(first.clone(), CloseCause::PasswordChange)]
	);
	assert!(stored(&h, &first).await.is_none());
	assert!(stored(&h, &luis).await.is_some());
	assert_eq!(h.notices_of(ANA), [SecurityNotice::PasswordChanged]);
	assert!(h.notices_of(LUIS).is_empty());
}

// FR-103: late or repeated, it leaves what was opened with the new password
async fn a_late_password_change_notice_keeps_the_newer_sessions(h: FlowHarness) {
	let old = h.sign_in(ANA, ANA_PASSWORD, &browser()).await;
	let changed_at = h.now();
	h.advance(60);
	let new = h.sign_in(ANA, ANA_PASSWORD, &browser()).await;
	for _ in 0..2 {
		h.noticing_flow
			.close_sessions_of_account(&h.sub(ANA), CloseCause::PasswordChange, Some(changed_at))
			.await
			.unwrap();
	}
	assert!(stored(&h, &old).await.is_none());
	let kept = stored(&h, &new).await.expect("opened after the change");
	assert!(kept.is_valid_at(h.now()));
	assert_eq!(h.notices_of(ANA), [SecurityNotice::PasswordChanged]);
}

async fn a_repeated_account_removal_is_confirmed_without_another_notice(h: FlowHarness) {
	h.sign_in(ANA, ANA_PASSWORD, &browser()).await;
	for _ in 0..2 {
		h.flow
			.close_sessions_of_account(&h.sub(ANA), CloseCause::AccountRemoval, None)
			.await
			.unwrap();
	}
	assert_eq!(h.authorization.closed_notices().len(), 1);
}

// The sessions are closed at once; the notice waits for the maintenance
async fn an_account_removal_does_not_wait_for_authorization(h: FlowHarness) {
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser()).await;
	h.authorization.set_down(true);
	h.flow
		.close_sessions_of_account(&h.sub(ANA), CloseCause::AccountRemoval, None)
		.await
		.unwrap();
	let kept = stored(&h, &sid).await.expect("kept for the notice");
	assert!(!kept.is_valid_at(h.now()));
	h.authorization.set_down(false);
	h.flow.clean_up_sessions(10).await.unwrap();
	assert_eq!(
		h.authorization.closed_notices(),
		[(sid, CloseCause::AccountRemoval)]
	);
}

// --- FR-054 ---

// FR-054: «¿Cerrar sesión?» names the session
async fn the_confirmation_asks_to_close_the_only_session_of_the_browser(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let step = h
		.flow
		.prepare_logout(&h.cookies(&browser), &no_hints())
		.await
		.unwrap();
	assert_eq!(confirm_of(step), (sid.clone(), Some(ANA.to_owned())));
	// asking closes nothing and tells nobody
	assert!(stored(&h, &sid).await.unwrap().closed().is_none());
	assert!(h.authorization.closed_notices().is_empty());
	// a browser without sessions has nothing to close
	assert_eq!(
		h.flow
			.prepare_logout(&h.cookies(&self::browser()), &no_hints())
			.await
			.unwrap(),
		LogoutStep::NothingToClose
	);
}

// FR-055, BR-015
async fn with_several_sessions_and_no_hint_the_user_chooses(h: FlowHarness) {
	let (browser, ..) = two_accounts(&h).await;
	let step = h
		.flow
		.prepare_logout(&h.cookies(&browser), &no_hints())
		.await
		.unwrap();
	assert_eq!(emails_of(step), [ANA, LUIS]);
	// a logout_hint that is not an email is ignored: the user still chooses
	let ignored = LogoutHints {
		logout_hint: Some("not an email".into()),
		..LogoutHints::default()
	};
	let step = h
		.flow
		.prepare_logout(&h.cookies(&browser), &ignored)
		.await
		.unwrap();
	assert_eq!(emails_of(step), [ANA, LUIS]);
}

// FR-055: `sid`, `sub` of the `id_token_hint` or `logout_hint` say which
async fn a_hint_narrows_the_confirmation_to_one_session_and_an_unmatched_one_closes_nothing(
	h: FlowHarness,
) {
	let (browser, ana, luis) = two_accounts(&h).await;
	let cookies = h.cookies(&browser);
	let by_sid = LogoutHints {
		sid: Some(luis.clone()),
		..LogoutHints::default()
	};
	let step = h.flow.prepare_logout(&cookies, &by_sid).await.unwrap();
	assert_eq!(confirm_of(step), (luis.clone(), Some(LUIS.to_owned())));
	let by_sub = LogoutHints {
		sub: Some(h.sub(ANA)),
		..LogoutHints::default()
	};
	let step = h.flow.prepare_logout(&cookies, &by_sub).await.unwrap();
	assert_eq!(confirm_of(step), (ana.clone(), Some(ANA.to_owned())));
	let by_email = LogoutHints {
		logout_hint: Some("  LUIS@yimall.co ".into()),
		..LogoutHints::default()
	};
	let step = h.flow.prepare_logout(&cookies, &by_email).await.unwrap();
	assert_eq!(confirm_of(step), (luis.clone(), Some(LUIS.to_owned())));
	// the first hint present decides: a `sid` beats a `sub` of another account
	let both = LogoutHints {
		sid: Some(ana.clone()),
		sub: Some(h.sub(LUIS)),
		..LogoutHints::default()
	};
	let step = h.flow.prepare_logout(&cookies, &both).await.unwrap();
	assert_eq!(confirm_of(step).0, ana);
	// hints that match no session of this browser never fall back to «all»
	for hints in [
		LogoutHints {
			sid: Some(SessionId::generate().unwrap()),
			..LogoutHints::default()
		},
		LogoutHints {
			sub: Some(harness::sub_of(99)),
			..LogoutHints::default()
		},
		LogoutHints {
			logout_hint: Some("nadie@yimall.co".into()),
			..LogoutHints::default()
		},
	] {
		assert_eq!(
			h.flow.prepare_logout(&cookies, &hints).await.unwrap(),
			LogoutStep::NothingToClose
		);
	}
	// the session of another browser is not this browser's to close
	let other = self::browser();
	let stranger = h.sign_in(LUIS, LUIS_PASSWORD, &other).await;
	let hints = LogoutHints {
		sid: Some(stranger),
		..LogoutHints::default()
	};
	assert_eq!(
		h.flow.prepare_logout(&cookies, &hints).await.unwrap(),
		LogoutStep::NothingToClose
	);
}

// --- FR-056, FR-052, BR-015, BR-020, BR-026 ---

// FR-056, BR-015, FR-052, BR-020, BR-026
async fn confirming_closes_only_that_session_tells_authorization_and_deletes_it(h: FlowHarness) {
	let (browser, ana, luis) = two_accounts(&h).await;
	let before = h.now();
	let done = h
		.flow
		.confirm_logout(&h.cookies(&browser), &ana)
		.await
		.unwrap();
	assert_eq!(done.sid, ana);
	assert_eq!(done.slot.index(), 0, "the slot of the session that closed");
	// the notice carries the `sid` and the cause «cierre de sesión»
	assert_eq!(
		h.authorization.closed_notices(),
		[(ana.clone(), CloseCause::Logout)]
	);
	// the data of the session are gone (BR-020)
	assert!(stored(&h, &ana).await.is_none());
	// the other session is untouched and still valid
	let other = stored(&h, &luis).await.expect("the other session stays");
	assert!(other.closed().is_none() && other.is_valid_at(h.now()));
	assert_eq!(other.last_seen_at(), before);
	// the other account still gets SSO
	let id = h.request("req-luis", "");
	assert_eq!(
		h.flow.resolve(&id, &h.cookies(&browser)).await,
		Ok(NextStep::ReturnToAuthorization)
	);
	let delivered = h.delivered(&id);
	let [AuthenticationOutcome::Authenticated(result)] = delivered.as_slice() else {
		panic!("expected the session of the other account");
	};
	assert_eq!(result.sid, luis);
}

// FR-056: another tab arrives with a pending request after the logout
async fn after_a_logout_the_old_cookie_gives_no_sso(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let old_cookies = h.cookies(&browser);
	h.flow.confirm_logout(&old_cookies, &sid).await.unwrap();
	let id = h.request("req-tab", "");
	// the browser still sends the cookie it had (another tab, a stale copy)
	let step = h.flow.resolve(&id, &old_cookies).await.unwrap();
	assert_eq!(step, NextStep::Login { prefill: None });
	assert!(h.delivered(&id).is_empty(), "nothing is handed back");
	// and the confirmation has nothing to close
	assert_eq!(
		h.flow
			.prepare_logout(&old_cookies, &no_hints())
			.await
			.unwrap(),
		LogoutStep::NothingToClose
	);
	// closing it again is refused, not repeated
	assert_eq!(
		h.flow.confirm_logout(&old_cookies, &sid).await,
		Err(LogoutError::NotASession)
	);
	assert_eq!(h.authorization.closed_notices().len(), 1);
}

// FR-052, FR-090: the user is out even if authorization does not answer
async fn an_unreachable_authorization_does_not_keep_the_user_logged_in(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let cookies = h.cookies(&browser);
	h.authorization.set_down(true);
	let done = h.flow.confirm_logout(&cookies, &sid).await.unwrap();
	assert_eq!(done.sid, sid);
	assert!(h.authorization.closed_notices().is_empty());
	// closed, with its cause, kept only for the pending notice
	let kept = stored(&h, &sid).await.expect("kept for the notice");
	assert_eq!(kept.closed().map(|(_, c)| c), Some(CloseCause::Logout));
	assert!(!kept.is_valid_at(h.now()));
	assert_eq!(
		h.flow.prepare_logout(&cookies, &no_hints()).await.unwrap(),
		LogoutStep::NothingToClose
	);
	// authorization is back: the maintenance delivers the notice and deletes
	h.authorization.set_down(false);
	let report = h.flow.clean_up_sessions(10).await.unwrap();
	assert_eq!((report.removed, report.pending), (1, 0));
	assert_eq!(
		h.authorization.closed_notices(),
		[(sid.clone(), CloseCause::Logout)]
	);
	assert!(stored(&h, &sid).await.is_none());
}

// BR-015: a `sid` is a hint, never a credential
async fn a_forged_or_foreign_cookie_cannot_close_a_session(h: FlowHarness) {
	let victim = browser();
	let ana = h.sign_in(ANA, ANA_PASSWORD, &victim).await;
	let attacker = browser();
	let mine = h.sign_in(LUIS, LUIS_PASSWORD, &attacker).await;
	let victim_cookie = h.cookies(&victim).remove(0);
	let own_cookie = h.cookies(&attacker).remove(0);
	assert_eq!(victim_cookie.slot, own_cookie.slot, "both are in slot 0");

	let forged = SlotCookie::new(
		victim_cookie.slot,
		SessionCookie::generate().unwrap().hash(),
	);
	let wrong_slot = SlotCookie::new(
		identity_provider::authentication::domain::SessionSlot::new(3).unwrap(),
		victim_cookie.hash.clone(),
	);
	for cookies in [
		vec![],
		vec![forged],
		vec![wrong_slot],
		// the attacker's own valid cookie does not open the victim's session
		vec![own_cookie.clone()],
	] {
		assert_eq!(
			h.flow.confirm_logout(&cookies, &ana).await,
			Err(LogoutError::NotASession)
		);
	}
	assert!(stored(&h, &ana).await.unwrap().closed().is_none());
	assert!(h.authorization.closed_notices().is_empty());
	// the attacker can close their own session, and only that
	assert!(h.flow.confirm_logout(&[own_cookie], &mine).await.is_ok());
	assert!(stored(&h, &ana).await.unwrap().is_valid_at(h.now()));
}

// FR-056: only a valid session of this browser; nothing else is closed
async fn only_a_valid_session_the_browser_proves_can_be_closed(h: FlowHarness) {
	let browser = browser();
	let sub = h.sub(ANA);
	// an expired session is not a session to close: the maintenance owns it
	let expired = h
		.seed_session(&browser, &sub, 0, false, 2 * HOUR, 31 * MIN)
		.await;
	assert_eq!(
		h.flow.confirm_logout(&h.cookies(&browser), &expired).await,
		Err(LogoutError::NotASession)
	);
	let kept = stored(&h, &expired).await.unwrap();
	assert!(kept.closed().is_none(), "left for the expiration cleanup");

	// a cookie rotated by a re-authentication since is no longer the key
	let other = self::browser();
	let sid = h.sign_in(LUIS, LUIS_PASSWORD, &other).await;
	let stale = h.cookies(&other);
	h.advance(MIN);
	h.sign_in(LUIS, LUIS_PASSWORD, &other).await;
	assert_eq!(
		h.flow.confirm_logout(&stale, &sid).await,
		Err(LogoutError::NotASession)
	);
	assert!(stored(&h, &sid).await.unwrap().is_valid_at(h.now()));
	// an unknown `sid`
	assert_eq!(
		h.flow
			.confirm_logout(&h.cookies(&other), &SessionId::generate().unwrap())
			.await,
		Err(LogoutError::NotASession)
	);
}

// FR-089: the confirmation needs the emails; closing does not
async fn an_unavailable_directory_stops_the_confirmation_but_not_the_closing(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let cookies = h.cookies(&browser);
	h.identity.set_down(true);
	assert_eq!(
		h.flow.prepare_logout(&cookies, &no_hints()).await,
		Err(LogoutError::Unavailable)
	);
	assert!(h.flow.confirm_logout(&cookies, &sid).await.is_ok());
	assert!(stored(&h, &sid).await.is_none());
}

// FR-074, BR-007: only the session ends
async fn a_logout_leaves_the_known_browser_and_the_other_sessions_alone(h: FlowHarness) {
	let (browser, ana, luis) = two_accounts(&h).await;
	h.advance(10 * MIN);
	h.flow
		.confirm_logout(&h.cookies(&browser), &luis)
		.await
		.unwrap();
	// logging in again as the same account in the same browser opens a new
	// session in the freed slot and the browser is still known for the account
	let again = h.sign_in(LUIS, LUIS_PASSWORD, &browser).await;
	assert_ne!(again, luis, "a new session, a new sid");
	assert!(stored(&h, &ana).await.unwrap().is_valid_at(h.now()));
	assert_eq!(h.cookies(&browser).len(), 2);
	let known = h
		.stores
		.queries
		.is_known_browser(&h.sub(LUIS), &browser.hash(), h.now())
		.await
		.unwrap();
	assert!(known, "the logout does not forget the browser");
}
