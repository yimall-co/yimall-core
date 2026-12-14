//! Reloj manual para pruebas.

use std::sync::atomic::{AtomicI64, Ordering};

use crate::identity_and_accounts::application::ports::Clock;
use crate::shared_kernel::Timestamp;

/// Reloj que solo avanza cuando se le pide.
#[derive(Debug, Default)]
pub struct ManualClock(AtomicI64);

impl ManualClock {
	pub fn new(start: Timestamp) -> Self {
		Self(AtomicI64::new(start.epoch_secs()))
	}

	pub fn set(&self, at: Timestamp) {
		self.0.store(at.epoch_secs(), Ordering::SeqCst);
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_moves_when_asked() {
		let clock = ManualClock::new(Timestamp::from_epoch_secs(100));
		assert_eq!(clock.now().epoch_secs(), 100);
		clock.advance_secs(50);
		assert_eq!(clock.now().epoch_secs(), 150);
		clock.set(Timestamp::from_epoch_secs(7));
		assert_eq!(clock.now().epoch_secs(), 7);
	}
}
