//! Lifecycle of the session (US-006: FR-046 to FR-051, FR-053, BR-006,
//! BR-020, BR-026): the validity limits seen through the use cases, the idle
//! limit that restarts with each use, the closing of the expired sessions,
//! the notice to `authorization` and the deletion of the ended ones. The real
//! use cases over memory and, with `TEST_DATABASE_URL`, over PostgreSQL, with
//! a manual clock and the provisional in-memory `authorization`.
//! The creation and re-authentication of sessions (FR-046, FR-047, FR-050) are
//! in `authn_login.rs`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FlowHarness, LUIS};
use identity_provider::authentication::application::ports::AuthenticationOutcome;
use identity_provider::authentication::application::{CleanupReport, NextStep};
use identity_provider::authentication::domain::{BrowserId, CloseCause, Session, SessionId};

const MIN: i64 = 60;
const HOUR: i64 = 3_600;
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
	a_session_without_remember_me_expires_after_30_idle_minutes_or_12_hours,
	a_session_with_remember_me_expires_after_7_idle_days_or_30_days,
	each_use_restarts_the_idle_limit_but_never_the_absolute_one,
	the_cleanup_closes_the_expired_with_cause_expiration_tells_authorization_and_deletes_them,
	an_unreachable_authorization_keeps_the_notices_pending_until_it_answers,
	the_cleanup_never_touches_a_valid_session,
	the_cleanup_works_in_batches_and_in_order,
	the_cleanup_delivers_the_pending_notices_of_other_closings,
	the_notice_of_an_ended_session_is_not_repeated_once_it_was_delivered,
);

// --- helpers ---

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

async fn stored(h: &FlowHarness, sid: &SessionId) -> Option<Session> {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	let found = tx.sessions().find_by_id(sid).await.expect("find");
	// The read locks the row, and dropping the transaction releases it a moment
	// later: a cleanup right after would skip it.
	tx.commit().await.expect("commit");
	found
}

/// Does the browser still get SSO from its session? (A session is used, and
/// handed back, only if it is valid.)
async fn gives_sso(h: &FlowHarness, browser: &BrowserId, request: &str) -> bool {
	let id = h.request(request, "");
	let step = h
		.flow
		.resolve(&id, &h.cookies(browser))
		.await
		.expect("resolve");
	match step {
		NextStep::ReturnToAuthorization => {
			assert!(matches!(
				h.delivered(&id).as_slice(),
				[AuthenticationOutcome::Authenticated(_)]
			));
			true
		}
		NextStep::Login { .. } => {
			assert!(h.delivered(&id).is_empty());
			false
		}
		other => panic!("unexpected step {other:?}"),
	}
}

// --- FR-048, FR-049, BR-006 ---

// FR-048, BR-006: the table of US-006, plus the exact boundaries
async fn a_session_without_remember_me_expires_after_30_idle_minutes_or_12_hours(h: FlowHarness) {
	// (created ago, idle, valid?)
	let cases = [
		(2 * HOUR, 29 * MIN, true),
		(2 * HOUR, 30 * MIN, true),
		(2 * HOUR, 30 * MIN + 1, false),
		(12 * HOUR + 1, MIN, false),
		(12 * HOUR, MIN, true),
		(12 * HOUR, 0, true),
	];
	let sub = h.sub(ANA);
	for (n, (created, idle, valid)) in cases.into_iter().enumerate() {
		let browser = browser();
		h.seed_session(&browser, &sub, 0, false, created, idle)
			.await;
		assert_eq!(
			gives_sso(&h, &browser, &format!("req-std-{n}")).await,
			valid,
			"created {created}s ago, idle {idle}s"
		);
	}
}

// FR-049, BR-006
async fn a_session_with_remember_me_expires_after_7_idle_days_or_30_days(h: FlowHarness) {
	let cases = [
		(10 * DAY, 6 * DAY, true),
		(10 * DAY, 7 * DAY, true),
		(10 * DAY, 7 * DAY + MIN, false),
		(30 * DAY + MIN, HOUR, false),
		(30 * DAY, HOUR, true),
		// the remembered limits are not the standard ones
		(13 * HOUR, 31 * MIN, true),
	];
	let sub = h.sub(ANA);
	for (n, (created, idle, valid)) in cases.into_iter().enumerate() {
		let browser = browser();
		h.seed_session(&browser, &sub, 0, true, created, idle).await;
		assert_eq!(
			gives_sso(&h, &browser, &format!("req-rem-{n}")).await,
			valid,
			"created {created}s ago, idle {idle}s"
		);
	}
}

// glossary, BR-006: every use restarts the idle limit; the absolute one stays
async fn each_use_restarts_the_idle_limit_but_never_the_absolute_one(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let created = h.now();
	// used every 25 minutes: always inside the 30-minute idle limit
	for n in 0..28 {
		h.advance(25 * MIN);
		assert!(
			gives_sso(&h, &browser, &format!("req-use-{n}")).await,
			"use {n}"
		);
		let session = stored(&h, &sid).await.expect("stored");
		assert_eq!(session.last_seen_at(), h.now(), "the use is recorded");
		assert_eq!(session.created_at(), created, "creation never moves");
	}
	// 11h40m after creation; one more use stays inside the 12 hours
	assert_eq!(created.secs_until(h.now()), 28 * 25 * MIN);
	h.advance(15 * MIN);
	assert!(gives_sso(&h, &browser, "req-last").await);
	// exactly 12 hours after creation: still valid at the limit, never after
	h.advance(5 * MIN);
	assert_eq!(created.secs_until(h.now()), 12 * HOUR);
	assert!(gives_sso(&h, &browser, "req-limit").await);
	h.advance(1);
	assert!(
		!gives_sso(&h, &browser, "req-over").await,
		"used a second ago, but past the absolute limit"
	);
}

// --- FR-051, FR-053, BR-020, BR-026 ---

// FR-051, FR-053, BR-020, BR-026
async fn the_cleanup_closes_the_expired_with_cause_expiration_tells_authorization_and_deletes_them(
	h: FlowHarness,
) {
	let (a, b) = (browser(), browser());
	let (ana, luis) = (h.sub(ANA), h.sub(LUIS));
	let idle = h.seed_session(&a, &ana, 0, false, 2 * HOUR, 31 * MIN).await;
	let absolute = h.seed_session(&b, &luis, 0, true, 31 * DAY, MIN).await;
	let valid = h.seed_session(&b, &ana, 1, false, HOUR, 5 * MIN).await;

	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(
		report,
		CleanupReport {
			expired: 2,
			removed: 2,
			pending: 0
		}
	);
	// the notice carries the `sid` and the cause `expiration`, nothing else
	let mut notices = h.authorization.closed_notices();
	notices.sort_by(|x, y| x.0.as_str().cmp(y.0.as_str()));
	let mut expected = vec![
		(idle.clone(), CloseCause::Expiration),
		(absolute.clone(), CloseCause::Expiration),
	];
	expected.sort_by(|x, y| x.0.as_str().cmp(y.0.as_str()));
	assert_eq!(notices, expected);
	// FR-051: the data of the ended sessions, IP and browser included, are gone
	assert!(stored(&h, &idle).await.is_none());
	assert!(stored(&h, &absolute).await.is_none());
	// the valid one is untouched
	let valid = stored(&h, &valid).await.expect("valid session stays");
	assert!(valid.closed().is_none() && valid.is_valid_at(h.now()));
	assert!(gives_sso(&h, &b, "req-after").await);
}

// FR-053, FR-090: without an answer nothing is lost
async fn an_unreachable_authorization_keeps_the_notices_pending_until_it_answers(h: FlowHarness) {
	let b = browser();
	let sid = h
		.seed_session(&b, &h.sub(ANA), 0, false, 2 * HOUR, 31 * MIN)
		.await;
	h.authorization.set_down(true);
	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(
		report,
		CleanupReport {
			expired: 1,
			removed: 0,
			pending: 1
		}
	);
	assert!(h.authorization.closed_notices().is_empty());
	// the session is closed, with its cause, and kept only for the notice
	let kept = stored(&h, &sid).await.expect("kept for the notice");
	assert_eq!(
		kept.closed().map(|(_, cause)| cause),
		Some(CloseCause::Expiration)
	);
	assert!(!kept.is_valid_at(h.now()));

	// the next run, with authorization back, delivers it once and deletes it
	h.authorization.set_down(false);
	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(
		report,
		CleanupReport {
			expired: 0,
			removed: 1,
			pending: 0
		}
	);
	assert_eq!(
		h.authorization.closed_notices(),
		[(sid.clone(), CloseCause::Expiration)]
	);
	assert!(stored(&h, &sid).await.is_none());
}

// BR-006, BR-020: a valid session is never closed or deleted by the cleanup
async fn the_cleanup_never_touches_a_valid_session(h: FlowHarness) {
	let (a, b, c) = (browser(), browser(), browser());
	let ana = h.sub(ANA);
	// the three at their exact limits are still valid
	let idle_limit = h.seed_session(&a, &ana, 0, false, HOUR, 30 * MIN).await;
	let absolute_limit = h.seed_session(&b, &ana, 0, false, 12 * HOUR, MIN).await;
	let remembered = h.seed_session(&c, &ana, 0, true, 20 * DAY, 7 * DAY).await;
	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(report, CleanupReport::default());
	assert!(h.authorization.closed_notices().is_empty());
	for sid in [idle_limit, absolute_limit, remembered] {
		let session = stored(&h, &sid).await.expect("still there");
		assert!(session.closed().is_none());
		assert!(session.is_valid_at(h.now()));
	}
	// one second later they are due
	h.advance(1);
	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(report.expired, 3);
	assert_eq!(report.removed, 3);
}

// batches: all of them are handled, oldest first
async fn the_cleanup_works_in_batches_and_in_order(h: FlowHarness) {
	let ana = h.sub(ANA);
	let mut expected = Vec::new();
	for n in 0..5_i64 {
		let b = browser();
		// created 2h + n minutes ago: the higher `n`, the older
		let sid = h
			.seed_session(&b, &ana, 0, false, 2 * HOUR + (5 - n) * MIN, 40 * MIN)
			.await;
		expected.push(sid);
	}
	let report = h.flow.clean_up_sessions(2).await.expect("cleanup");
	assert_eq!(
		report,
		CleanupReport {
			expired: 5,
			removed: 5,
			pending: 0
		}
	);
	let sids: Vec<SessionId> = h
		.authorization
		.closed_notices()
		.into_iter()
		.map(|(sid, cause)| {
			assert_eq!(cause, CloseCause::Expiration);
			sid
		})
		.collect();
	// oldest creation first: the last one seeded was created the longest ago
	// (`5 - n` is largest for n = 0), so the order is the seeding order
	assert_eq!(sids, expected);
	// a batch of zero still makes progress
	let b = browser();
	h.seed_session(&b, &ana, 0, false, 2 * HOUR, 40 * MIN).await;
	let report = h.flow.clean_up_sessions(0).await.expect("cleanup");
	assert_eq!(report.removed, 1);
}

// FR-050, FR-052: sessions closed by other paths are announced too
async fn the_cleanup_delivers_the_pending_notices_of_other_closings(h: FlowHarness) {
	// the sixth account of a browser closes one to make room (decision 11:
	// cause `logout`)
	let b = browser();
	let mut sids = Vec::new();
	for n in 0..5_u8 {
		let sub = harness::sub_of(100 + n);
		sids.push(h.seed_session(&b, &sub, n, false, 10 * MIN, MIN).await);
	}
	let closing = sids[2].clone();
	let request = h.request("req-sixth", "");
	let mut command = h.command(&request, ANA, ANA_PASSWORD, &b, harness::IP);
	command.close_session = Some(closing.clone());
	h.flow.login(command).await.expect("login closes one");
	assert!(h.authorization.closed_notices().is_empty());
	let kept = stored(&h, &closing).await.expect("closed, notice pending");
	assert_eq!(kept.closed().map(|(_, c)| c), Some(CloseCause::Logout));

	let report = h.flow.clean_up_sessions(10).await.expect("cleanup");
	assert_eq!(
		report,
		CleanupReport {
			expired: 0,
			removed: 1,
			pending: 0
		}
	);
	assert_eq!(
		h.authorization.closed_notices(),
		[(closing.clone(), CloseCause::Logout)]
	);
	assert!(stored(&h, &closing).await.is_none());
	// the other four and the new one are still open
	for sid in sids.iter().filter(|sid| **sid != closing) {
		assert!(stored(&h, sid).await.expect("open").closed().is_none());
	}
}

// at-least-once, but not again after the answer
async fn the_notice_of_an_ended_session_is_not_repeated_once_it_was_delivered(h: FlowHarness) {
	let b = browser();
	h.seed_session(&b, &h.sub(LUIS), 0, false, 2 * HOUR, 31 * MIN)
		.await;
	for _ in 0..3 {
		h.flow.clean_up_sessions(10).await.expect("cleanup");
	}
	assert_eq!(h.authorization.closed_notices().len(), 1);
}
