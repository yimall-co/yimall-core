//! Retention of the transient state (section 12 of the SPEC): the periodic
//! maintenance deletes the lockout counters and blocks, the pending logins,
//! the email codes and their sends, the password recoveries and the known
//! browsers once they can no longer affect any decision (BR-008, BR-011,
//! BR-016, BR-029). Memory and, with `TEST_DATABASE_URL`, PostgreSQL.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::time::Duration;

use backends::{MemoryBackend, PgBackend, Stores};
use harness::{FlowHarness, T0};
use identity_provider::authentication::domain::{
	AttemptKey, BrowserId, BrowserIdHash, CodeHash, CodePurpose, EmailCode, IdentifierHash,
	KnownBrowser, NewPendingLogin, NewRecovery, PasswordRecovery, PendingLogin, PendingLoginHandle,
	PendingStep, RecoveryHandle, RecoveryStage, SourceIp, Subject,
};
use identity_provider::authentication::infrastructure::spawn_session_maintenance;
use identity_provider::shared_kernel::Timestamp;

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
	the_periodic_maintenance_purges_the_expired_state,
	each_kind_of_state_stays_until_it_can_no_longer_count,
	a_backlog_is_drained_in_bounded_batches,
	each_repository_deletes_no_more_than_asked,
);

// --- helpers ---

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn sub(n: u8) -> Subject {
	Subject::restore(&format!("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a{n:02x}")).expect("valid sub")
}

fn pair() -> AttemptKey {
	AttemptKey::of(
		"ana@yimall.co",
		SourceIp::new("203.0.113.5".parse().expect("ip")),
	)
}

fn browser() -> BrowserIdHash {
	BrowserId::generate().expect("randomness").hash()
}

/// One row of every kind of transient state, all born at `T0`.
struct Seeded {
	pending: PendingLoginHandle,
	recovery: RecoveryHandle,
	browser: BrowserIdHash,
}

async fn seed(stores: &Stores) -> Seeded {
	let seeded = Seeded {
		pending: PendingLoginHandle::generate().expect("randomness"),
		recovery: RecoveryHandle::generate().expect("randomness"),
		browser: browser(),
	};
	let mut tx = stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.add_failure(&pair(), at(0))
		.await
		.expect("failure");
	tx.login_attempts()
		.block(&pair(), at(300))
		.await
		.expect("block");
	tx.pending_logins()
		.save(&PendingLogin::begin(
			NewPendingLogin {
				hash: seeded.pending.hash(),
				request_id: "req-1".to_owned(),
				sub: sub(1),
				identifier: IdentifierHash::of("ana@yimall.co"),
				browser: seeded.browser.clone(),
				remember: false,
				close_session: None,
				step: PendingStep::SecondFactor,
				step_up: None,
			},
			at(0),
		))
		.await
		.expect("pending");
	tx.recoveries()
		.save(&PasswordRecovery::begin(
			NewRecovery {
				hash: seeded.recovery.hash(),
				request_id: "req-1".to_owned(),
				sub: sub(1),
				identifier: IdentifierHash::of("ana@yimall.co"),
				browser: seeded.browser.clone(),
				stage: RecoveryStage::NewPassword,
				second_factor_verified: false,
			},
			at(0),
		))
		.await
		.expect("recovery");
	tx.email_codes()
		.save(&EmailCode::restore(
			sub(1),
			CodePurpose::SecondFactor,
			CodeHash::restore("salt$digest").expect("hash"),
			at(0),
			0,
		))
		.await
		.expect("code");
	tx.email_codes()
		.record_send(&sub(1), at(0))
		.await
		.expect("send");
	tx.known_browsers()
		.save(&KnownBrowser::authenticated(
			sub(1),
			seeded.browser.clone(),
			at(0),
		))
		.await
		.expect("known browser");
	tx.commit().await.expect("commit");
	seeded
}

/// Names of the kinds of seeded state still stored.
async fn left(stores: &Stores, seeded: &Seeded) -> Vec<&'static str> {
	let mut left = Vec::new();
	// A block that is stored shows up when asked about an earlier instant.
	if stores
		.lockout
		.blocked_until(&pair(), at(-1))
		.await
		.expect("block")
		.is_some()
	{
		left.push("block");
	}
	let mut tx = stores.uow.begin().await.expect("begin");
	if tx
		.login_attempts()
		.count_failures_after(&pair(), at(-1))
		.await
		.expect("failures")
		> 0
	{
		left.push("failure");
	}
	if tx
		.pending_logins()
		.find(&seeded.pending.hash())
		.await
		.expect("pending")
		.is_some()
	{
		left.push("pending");
	}
	if tx
		.recoveries()
		.find(&seeded.recovery.hash())
		.await
		.expect("recovery")
		.is_some()
	{
		left.push("recovery");
	}
	if tx
		.email_codes()
		.find(&sub(1))
		.await
		.expect("code")
		.is_some()
	{
		left.push("code");
	}
	if !tx
		.email_codes()
		.sends_after(&sub(1), at(-1))
		.await
		.expect("sends")
		.is_empty()
	{
		left.push("send");
	}
	if tx
		.known_browsers()
		.find(&sub(1), &seeded.browser)
		.await
		.expect("known browser")
		.is_some()
	{
		left.push("known_browser");
	}
	left
}

// --- the wired task ---

// Section 12: the running maintenance task deletes the expired state
async fn the_periodic_maintenance_purges_the_expired_state(h: FlowHarness) {
	let seeded = seed(&h.stores).await;
	h.advance(91 * DAY);
	let task = spawn_session_maintenance(h.flow.clone(), Duration::from_millis(10));
	let purged = tokio::time::timeout(Duration::from_secs(10), async {
		while !left(&h.stores, &seeded).await.is_empty() {
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await;
	task.shutdown().await;
	assert!(purged.is_ok(), "left: {:?}", left(&h.stores, &seeded).await);
}

// --- exact boundaries ---

const EVERYTHING: [&str; 7] = [
	"block",
	"failure",
	"pending",
	"recovery",
	"code",
	"send",
	"known_browser",
];

// BR-008, BR-011, BR-016, BR-029: a row goes away at the instant it stops
// counting, not a second before
async fn each_kind_of_state_stays_until_it_can_no_longer_count(h: FlowHarness) {
	let seeded = seed(&h.stores).await;
	let mut elapsed = 0;
	for (instant, purged, remaining) in [
		(299, 0, &EVERYTHING[..]),
		// the 5-minute window and the 300-second block
		(300, 2, &EVERYTHING[2..]),
		(599, 0, &EVERYTHING[2..]),
		// pending login, recovery and email code: 10 minutes
		(600, 3, &EVERYTHING[5..]),
		(899, 0, &EVERYTHING[5..]),
		// 3 sends per 15 minutes
		(900, 1, &EVERYTHING[6..]),
		// a browser is still known at the last instant of the 90 days
		(90 * DAY, 0, &EVERYTHING[6..]),
		(90 * DAY + 1, 1, &EVERYTHING[7..]),
	] {
		h.advance(instant - elapsed);
		elapsed = instant;
		let report = h.flow.purge_expired_state(10).await.expect("purge");
		assert_eq!(report, purged, "purged at {instant}");
		assert_eq!(left(&h.stores, &seeded).await, remaining, "at {instant}");
	}
}

// --- batches ---

// A backlog larger than a batch is drained by one run, batch by batch
async fn a_backlog_is_drained_in_bounded_batches(h: FlowHarness) {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	for _ in 0..5 {
		tx.login_attempts()
			.add_failure(&pair(), at(0))
			.await
			.expect("failure");
		tx.email_codes()
			.record_send(&sub(1), at(0))
			.await
			.expect("send");
	}
	tx.commit().await.expect("commit");
	h.advance(900);
	assert_eq!(h.flow.purge_expired_state(2).await.expect("purge"), 10);
	assert_eq!(h.flow.purge_expired_state(0).await.expect("purge"), 0);
}

// Each port call is bounded by its limit, whatever is waiting
async fn each_repository_deletes_no_more_than_asked(h: FlowHarness) {
	let seeded = seed(&h.stores).await;
	let later = at(91 * DAY);
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.add_failure(&pair(), at(0))
		.await
		.expect("failure");
	for limit in [0, 1] {
		// one row per table: failures and blocks, codes and sends share a port
		let per_table = limit as u64;
		let attempts = tx.login_attempts().purge_expired(later, limit).await;
		assert_eq!(attempts.expect("attempts"), 2 * per_table);
		let pending = tx.pending_logins().purge_expired(later, limit).await;
		assert_eq!(pending.expect("pending"), per_table);
		let recoveries = tx.recoveries().purge_expired(later, limit).await;
		assert_eq!(recoveries.expect("recoveries"), per_table);
		let codes = tx.email_codes().purge_expired(later, limit).await;
		assert_eq!(codes.expect("codes"), 2 * per_table);
		let browsers = tx.known_browsers().purge_expired(later, limit).await;
		assert_eq!(browsers.expect("browsers"), per_table);
	}
	tx.commit().await.expect("commit");
	// the second of the two failures is what is left
	assert_eq!(left(&h.stores, &seeded).await, ["failure"]);
}
