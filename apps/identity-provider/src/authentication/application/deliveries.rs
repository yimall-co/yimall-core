//! Emails that go out after the answer.
//!
//! The password recovery does not wait for the email provider: its delay, only
//! for an account that exists, would tell it from one that does not (FR-059,
//! BR-012).

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::task::JoinSet;

/// The deliveries in progress. Cloning shares them.
#[derive(Clone, Default)]
pub struct EmailDeliveries(Arc<Mutex<JoinSet<()>>>);

impl EmailDeliveries {
	pub(super) fn start(&self, delivery: impl Future<Output = ()> + Send + 'static) {
		let mut tasks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
		// Forget the ones that ended, so the set does not grow.
		while tasks.try_join_next().is_some() {}
		tasks.spawn(delivery);
	}

	/// Waits for the deliveries started so far. At shutdown, so nobody is left
	/// waiting for a code that was stored but never sent.
	pub async fn finish(&self) {
		let mut started =
			std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
		while started.join_next().await.is_some() {}
	}
}
