//! Reloj manual para pruebas.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::client_registry::application::ports::Clock;
use crate::shared_kernel::Timestamp;

/// Reloj controlado por la prueba. Clonarlo comparte el mismo instante.
#[derive(Debug, Clone)]
pub struct ManualClock {
	epoch_secs: Arc<AtomicI64>,
}

impl ManualClock {
	pub fn new(start: Timestamp) -> Self {
		Self {
			epoch_secs: Arc::new(AtomicI64::new(start.epoch_secs())),
		}
	}

	pub fn set(&self, instant: Timestamp) {
		self.epoch_secs
			.store(instant.epoch_secs(), Ordering::SeqCst);
	}

	pub fn advance_secs(&self, secs: i64) {
		self.epoch_secs.fetch_add(secs, Ordering::SeqCst);
	}
}

impl Clock for ManualClock {
	fn now(&self) -> Timestamp {
		Timestamp::from_epoch_secs(self.epoch_secs.load(Ordering::SeqCst))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn it_starts_at_the_given_instant_and_can_be_set_and_advanced() {
		let clock = ManualClock::new(Timestamp::from_epoch_secs(100));
		assert_eq!(clock.now().epoch_secs(), 100);
		clock.advance_secs(86_400);
		assert_eq!(clock.now().epoch_secs(), 86_500);
		clock.set(Timestamp::from_epoch_secs(5));
		assert_eq!(clock.now().epoch_secs(), 5);
	}

	#[test]
	fn clones_share_the_same_time() {
		let clock = ManualClock::new(Timestamp::from_epoch_secs(1));
		let other = clock.clone();
		clock.advance_secs(10);
		assert_eq!(other.now().epoch_secs(), 11);
	}

	#[test]
	fn it_is_usable_behind_the_port() {
		let clock: &dyn Clock = &ManualClock::new(Timestamp::from_epoch_secs(7));
		assert_eq!(clock.now().epoch_secs(), 7);
	}
}
