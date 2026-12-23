//! Lockout by failed attempts (US-010: FR-070, FR-071, BR-011, BR-012, BR-029)
//! over the real login flow, in memory and, with `TEST_DATABASE_URL`, over
//! PostgreSQL. Only password failures exist in this task; second-factor
//! failures count in the same counter when that flow arrives.
//!
//! Not covered here: the security notice of FR-072 (it needs to know whether
//! the identifier is an account and belongs to the notifications task).

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FlowHarness, IP, LUIS, LUIS_PASSWORD, T0};
use identity_provider::authentication::application::ports::AuthenticationOutcome;
use identity_provider::authentication::application::{LoginError, LoginOutcome};
use identity_provider::authentication::domain::{AttemptKey, BrowserId, SourceIp};
use identity_provider::shared_kernel::Timestamp;

const OTHER_IP: &str = "198.51.100.7";

macro_rules! lockout_tests {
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

lockout_tests!(
	the_tenth_failure_in_five_minutes_blocks_the_pair_for_300_seconds,
	failures_outside_the_five_minute_window_do_not_block,
	the_window_slides,
	a_blocked_pair_is_rejected_without_checking_credentials,
	another_ip_or_another_identifier_is_not_blocked,
	the_block_ends_after_300_seconds,
	attempts_during_the_block_do_not_extend_it,
	existing_and_missing_accounts_lock_out_alike,
	empty_identifiers_count_as_failures_without_asking_identity,
	the_identifier_is_normalized_and_ipv4_mapped_addresses_collapse,
	a_missing_source_ip_fails_closed_and_counts_nothing,
	concurrent_failures_of_a_pair_block_it,
	a_correct_password_is_not_a_failure,
);

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn key(identifier: &str, ip: &str) -> AttemptKey {
	AttemptKey::of(identifier, SourceIp::new(ip.parse().expect("ip")))
}

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

/// One wrong-password attempt of `identifier` from `ip` at the current instant.
async fn fail(h: &FlowHarness, identifier: &str, ip: &str) -> Result<LoginOutcome, LoginError> {
	let id = h.request(&format!("req-{}", next()), "");
	h.flow
		.login(h.command(&id, identifier, "wrong-password", &browser(), ip))
		.await
}

/// One attempt with the right password of Ana.
async fn right(h: &FlowHarness, ip: &str) -> Result<LoginOutcome, LoginError> {
	let id = h.request(&format!("req-{}", next()), "");
	h.flow
		.login(h.command(&id, ANA, ANA_PASSWORD, &browser(), ip))
		.await
}

fn next() -> usize {
	static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
	NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

async fn blocked_until(h: &FlowHarness, identifier: &str, ip: &str) -> Option<Timestamp> {
	h.stores
		.lockout
		.blocked_until(&key(identifier, ip), h.now())
		.await
		.expect("lockout read")
}

fn is_invalid(outcome: &Result<LoginOutcome, LoginError>) -> bool {
	matches!(outcome, Err(LoginError::InvalidCredentials))
}

// FR-070, BR-011
async fn the_tenth_failure_in_five_minutes_blocks_the_pair_for_300_seconds(h: FlowHarness) {
	for _ in 0..9 {
		assert!(is_invalid(&fail(&h, ANA, IP).await));
		h.advance(20);
	}
	assert_eq!(
		blocked_until(&h, ANA, IP).await,
		None,
		"nine failures do not block"
	);
	h.advance(60 - 20);
	assert_eq!(h.now(), at(220), "the tenth failure comes at +220 s");
	// the failure itself is answered as any other wrong password
	assert!(is_invalid(&fail(&h, ANA, IP).await));
	assert_eq!(blocked_until(&h, ANA, IP).await, Some(at(220 + 300)));
}

// FR-070: failures of more than 5 minutes ago no longer count
async fn failures_outside_the_five_minute_window_do_not_block(h: FlowHarness) {
	for _ in 0..9 {
		fail(&h, ANA, IP).await.ok();
	}
	h.advance(301);
	assert!(is_invalid(&fail(&h, ANA, IP).await));
	assert_eq!(blocked_until(&h, ANA, IP).await, None);
	// a failure exactly 300 s old is already outside (the window is open at its start)
	let edge = FlowHarness::new(MemoryBackend::new().stores());
	for _ in 0..9 {
		fail(&edge, ANA, IP).await.ok();
	}
	edge.advance(300);
	assert!(is_invalid(&fail(&edge, ANA, IP).await));
	assert_eq!(blocked_until(&edge, ANA, IP).await, None);
	// 299 s old still counts
	let inside = FlowHarness::new(MemoryBackend::new().stores());
	for _ in 0..9 {
		fail(&inside, ANA, IP).await.ok();
	}
	inside.advance(299);
	fail(&inside, ANA, IP).await.ok();
	assert_eq!(blocked_until(&inside, ANA, IP).await, Some(at(299 + 300)));
}

// BR-029: sliding window
async fn the_window_slides(h: FlowHarness) {
	h.advance(180);
	for _ in 0..5 {
		fail(&h, ANA, IP).await.ok();
	}
	h.advance(180);
	for _ in 0..4 {
		fail(&h, ANA, IP).await.ok();
	}
	assert_eq!(blocked_until(&h, ANA, IP).await, None);
	h.advance(60);
	fail(&h, ANA, IP).await.ok();
	assert_eq!(
		blocked_until(&h, ANA, IP).await,
		Some(at(180 + 180 + 60 + 300))
	);
}

// FR-071: no credential is checked while blocked
async fn a_blocked_pair_is_rejected_without_checking_credentials(h: FlowHarness) {
	for _ in 0..10 {
		fail(&h, ANA, IP).await.ok();
	}
	let checked = h.identity.calls();
	let rejected = right(&h, IP).await;
	assert!(matches!(
		rejected,
		Err(LoginError::Blocked {
			remaining_secs: 300
		})
	));
	h.advance(100);
	assert!(matches!(
		right(&h, IP).await,
		Err(LoginError::Blocked {
			remaining_secs: 200
		})
	));
	assert_eq!(h.identity.calls(), checked, "identity is not asked");
}

// FR-071: the block belongs to the pair
async fn another_ip_or_another_identifier_is_not_blocked(h: FlowHarness) {
	for _ in 0..10 {
		fail(&h, ANA, IP).await.ok();
	}
	assert!(matches!(
		right(&h, OTHER_IP).await,
		Ok(LoginOutcome::Authenticated { .. })
	));
	let id = h.request("req-luis", "");
	let outcome = h
		.flow
		.login(h.command(&id, LUIS, LUIS_PASSWORD, &browser(), IP))
		.await;
	assert!(matches!(outcome, Ok(LoginOutcome::Authenticated { .. })));
	assert!(blocked_until(&h, ANA, OTHER_IP).await.is_none());
	assert!(blocked_until(&h, LUIS, IP).await.is_none());
}

// FR-071: the block lasts 300 seconds
async fn the_block_ends_after_300_seconds(h: FlowHarness) {
	for _ in 0..10 {
		fail(&h, ANA, IP).await.ok();
	}
	h.advance(299);
	assert!(matches!(
		right(&h, IP).await,
		Err(LoginError::Blocked { remaining_secs: 1 })
	));
	h.advance(1);
	assert!(matches!(
		right(&h, IP).await,
		Ok(LoginOutcome::Authenticated { .. })
	));
	// the window cleared with the block: a new wrong password does not block again
	h.advance(1);
	for _ in 0..3 {
		assert!(is_invalid(&fail(&h, ANA, IP).await));
	}
	assert_eq!(blocked_until(&h, ANA, IP).await, None);
}

// Rejected attempts are not failures: the block does not grow
async fn attempts_during_the_block_do_not_extend_it(h: FlowHarness) {
	for _ in 0..10 {
		fail(&h, ANA, IP).await.ok();
	}
	let until = blocked_until(&h, ANA, IP).await;
	assert_eq!(until, Some(at(300)));
	for _ in 0..5 {
		h.advance(10);
		assert!(matches!(
			fail(&h, ANA, IP).await,
			Err(LoginError::Blocked { .. })
		));
	}
	assert_eq!(blocked_until(&h, ANA, IP).await, until);
}

// BR-012: nothing tells an account from a missing one
async fn existing_and_missing_accounts_lock_out_alike(h: FlowHarness) {
	for identifier in [ANA, "nadie@yimall.co"] {
		for attempt in 1..=10 {
			assert!(
				is_invalid(&fail(&h, identifier, IP).await),
				"{identifier} {attempt}"
			);
		}
		assert!(
			matches!(
				fail(&h, identifier, IP).await,
				Err(LoginError::Blocked {
					remaining_secs: 300
				})
			),
			"{identifier}"
		);
	}
}

// Section 13: empty identifier or password counts as a failure and does not ask identity
async fn empty_identifiers_count_as_failures_without_asking_identity(h: FlowHarness) {
	for _ in 0..10 {
		assert!(is_invalid(&fail(&h, "", IP).await));
	}
	assert_eq!(h.identity.calls(), 0);
	assert_eq!(blocked_until(&h, "", IP).await, Some(at(300)));
	assert!(matches!(
		fail(&h, "", IP).await,
		Err(LoginError::Blocked { .. })
	));
}

// The pair is the normalized identifier and the normalized IP
async fn the_identifier_is_normalized_and_ipv4_mapped_addresses_collapse(h: FlowHarness) {
	for (identifier, ip) in [
		("ANA@yimall.co", IP),
		("  ana@yimall.co", IP),
		("ana@YIMALL.co  ", "::ffff:203.0.113.5"),
	]
	.iter()
	.cycle()
	.take(10)
	{
		fail(&h, identifier, ip).await.ok();
	}
	assert_eq!(blocked_until(&h, ANA, IP).await, Some(at(300)));
	assert!(matches!(
		fail(&h, ANA, IP).await,
		Err(LoginError::Blocked { .. })
	));
}

// BR-011 needs the IP: fail closed
async fn a_missing_source_ip_fails_closed_and_counts_nothing(h: FlowHarness) {
	let id = h.request("req-1", "");
	for _ in 0..12 {
		let mut command = h.command(&id, ANA, "wrong-password", &browser(), IP);
		command.context = identity_provider::authentication::domain::RequestContext::none();
		assert!(matches!(
			h.flow.login(command).await,
			Err(LoginError::SourceIpUnknown)
		));
	}
	assert_eq!(h.identity.calls(), 0);
	assert!(matches!(
		right(&h, IP).await,
		Ok(LoginOutcome::Authenticated { .. })
	));
}

// BR-011: simultaneous failures of one pair are all counted
async fn concurrent_failures_of_a_pair_block_it(h: FlowHarness) {
	let attempts: Vec<_> = (0..12).map(|_| fail(&h, ANA, IP)).collect();
	let outcomes = futures_lite_join(attempts).await;
	assert!(outcomes.iter().all(|outcome| {
		is_invalid(outcome) || matches!(outcome, Err(LoginError::Blocked { .. }))
	}));
	assert_eq!(blocked_until(&h, ANA, IP).await, Some(at(300)));
	assert!(matches!(
		right(&h, IP).await,
		Err(LoginError::Blocked { .. })
	));
}

/// Runs the futures concurrently on the current task.
async fn futures_lite_join<F: std::future::Future>(futures: Vec<F>) -> Vec<F::Output> {
	let mut pending: Vec<std::pin::Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
	let mut done: Vec<Option<F::Output>> = pending.iter().map(|_| None).collect();
	std::future::poll_fn(|cx| {
		let mut all = true;
		for (slot, future) in done.iter_mut().zip(pending.iter_mut()) {
			if slot.is_none() {
				match future.as_mut().poll(cx) {
					std::task::Poll::Ready(value) => *slot = Some(value),
					std::task::Poll::Pending => all = false,
				}
			}
		}
		if all {
			std::task::Poll::Ready(())
		} else {
			std::task::Poll::Pending
		}
	})
	.await;
	done.into_iter().flatten().collect()
}

// A correct password (even of a disabled account) never counts
async fn a_correct_password_is_not_a_failure(h: FlowHarness) {
	h.identity.add(
		"luisa@yimall.co",
		"Ruta#2026",
		harness::FakeState::Inactive,
		false,
	);
	for _ in 0..15 {
		assert!(matches!(
			right(&h, IP).await,
			Ok(LoginOutcome::Authenticated { .. })
		));
		let id = h.request(&format!("req-{}", next()), "");
		let disabled = h
			.flow
			.login(h.command(&id, "luisa@yimall.co", "Ruta#2026", &browser(), IP))
			.await;
		assert!(matches!(disabled, Err(LoginError::AccountDisabled)));
	}
	assert_eq!(blocked_until(&h, ANA, IP).await, None);
	assert_eq!(blocked_until(&h, "luisa@yimall.co", IP).await, None);
	let delivered = h.delivered(
		&identity_provider::authentication::application::ports::PendingRequestId::parse("req-0")
			.unwrap(),
	);
	assert!(
		delivered
			.iter()
			.all(|o| matches!(o, AuthenticationOutcome::Authenticated(_)))
	);
}
