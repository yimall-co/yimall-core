//! Notices of a removed account to the other contexts (US-014: FR-049,
//! FR-050, BR-019), over the real outbox and relay of the context in memory
//! with fake receivers. The real receivers are in `authz_app.rs`.

#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use harness::{Harness, PASSWORD};
use identity_provider::identity_and_accounts::application::ports::{AccountNotices, RemovedState};
use identity_provider::identity_and_accounts::application::{
	AccountNoticeSubscriber, LifecycleAction,
};
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountState, AdminRole, RequestContext,
};
use identity_provider::identity_and_accounts::infrastructure::IdentityAdapters;
use identity_provider::outbox::{EventId, OutboxRelay, SubscriberRegistry};
use identity_provider::shared_kernel::DomainError;

const TOKEN: &str = "token-de-administracion-0123456789";

/// Keeps what it is told, when; refuses while it is down.
#[derive(Default)]
struct Receiver {
	down: AtomicBool,
	told: Mutex<Vec<(AccountId, RemovedState)>>,
}

impl Receiver {
	fn told(&self) -> Vec<(AccountId, RemovedState)> {
		self.told.lock().unwrap().clone()
	}
}

#[async_trait]
impl AccountNotices for Receiver {
	async fn account_removed(
		&self,
		_: &EventId,
		sub: &AccountId,
		state: RemovedState,
	) -> Result<(), DomainError> {
		self.told.lock().unwrap().push((sub.clone(), state));
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("down"));
		}
		Ok(())
	}
}

struct World {
	h: Harness,
	sub: AccountId,
	receivers: [Arc<Receiver>; 3],
	relay: OutboxRelay,
}

impl World {
	async fn new() -> Self {
		let adapters = IdentityAdapters::in_memory().with_admin_token(Some(TOKEN));
		let uow = adapters.unit_of_work.clone();
		let h = Harness::from_adapters(adapters, uow);
		let sub = h
			.seed_credentials(
				"ana@yimall.co",
				PASSWORD,
				AccountState::Active,
				AdminRole::NotGranted,
			)
			.await
			.id()
			.clone();
		let receivers: [Arc<Receiver>; 3] = Default::default();
		let registry = ["authorization", "authentication", "consent"]
			.into_iter()
			.zip(&receivers)
			.fold(SubscriberRegistry::new(), |registry, (name, receiver)| {
				AccountNoticeSubscriber::register(name, receiver.clone(), registry)
			});
		let clock = h.adapters.clock.clone();
		let relay = OutboxRelay::new(
			h.adapters.outbox.clone(),
			registry,
			Arc::new(move || clock.now()),
		);
		Self {
			h,
			sub,
			receivers,
			relay,
		}
	}

	async fn act(&self, action: LifecycleAction) {
		self.h
			.adapters
			.manage_account_lifecycle()
			.execute(
				Some(&format!("Bearer {TOKEN}")),
				self.sub.as_str(),
				action,
				&RequestContext::none(),
			)
			.await
			.unwrap();
	}

	async fn poll(&self) {
		while self.relay.poll_once().await.unwrap().progress() {}
	}

	fn counts(&self) -> [usize; 3] {
		[0, 1, 2].map(|i| self.receivers[i].told().len())
	}
}

// @FR-049: each removal, and only the removals, with the state reached
#[tokio::test]
async fn every_removal_is_told_to_the_three_contexts() {
	let w = World::new().await;
	w.act(LifecycleAction::Deactivate).await;
	w.act(LifecycleAction::Reactivate).await;
	w.act(LifecycleAction::Delete).await;
	w.h.advance(30 * 86_400);
	w.h.adapters.erase_due_accounts().run_once().await.unwrap();
	w.poll().await;
	for receiver in &w.receivers {
		assert_eq!(
			receiver.told(),
			[
				(w.sub.clone(), RemovedState::Deactivated),
				(w.sub.clone(), RemovedState::PendingDeletion),
				(w.sub.clone(), RemovedState::Deleted),
			]
		);
	}
}

// @FR-050: 1, 2, 4, 8… seconds up to 5 minutes, only to who did not confirm
#[tokio::test]
async fn only_who_did_not_confirm_is_told_again_with_growing_waits() {
	for index in 0..3 {
		retries_of(index).await;
	}
}

async fn retries_of(index: usize) {
	let w = World::new().await;
	let silent = &w.receivers[index];
	let told = |times: usize| {
		let mut counts = [1; 3];
		counts[index] = times;
		counts
	};
	silent.down.store(true, Ordering::SeqCst);
	w.act(LifecycleAction::Deactivate).await;
	w.poll().await;
	assert_eq!(w.counts(), [1, 1, 1]);
	for (attempt, wait) in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]
		.into_iter()
		.enumerate()
	{
		w.h.advance(wait - 1);
		w.poll().await;
		assert_eq!(w.counts(), told(attempt + 1), "before {wait} s");
		w.h.advance(1);
		w.poll().await;
		assert_eq!(w.counts(), told(attempt + 2), "after {wait} s");
	}
	silent.down.store(false, Ordering::SeqCst);
	w.h.advance(300);
	w.poll().await;
	let confirmed = w.counts();
	w.h.advance(3_600);
	w.poll().await;
	assert_eq!(w.counts(), confirmed, "the confirmation stops the retries");
}
