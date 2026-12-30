//! Clock moved by hand.

use std::sync::atomic::{AtomicI64, Ordering};

use crate::consent_and_grants::application::ports::Clock;
use crate::shared_kernel::Timestamp;

#[derive(Debug)]
pub struct ManualClock(AtomicI64);

impl ManualClock {
	pub fn new(start: Timestamp) -> Self {
		Self(AtomicI64::new(start.epoch_secs()))
	}

	pub fn advance_secs(&self, secs: i64) {
		self.0.fetch_add(secs, Ordering::SeqCst);
	}
}

impl Clock for ManualClock {
	fn now(&self) -> Timestamp {
		Timestamp::from_epoch_secs(self.0.load(Ordering::SeqCst))
	}
}
