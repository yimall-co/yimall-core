//! Reloj del sistema.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::identity_and_accounts::application::ports::Clock;
use crate::shared_kernel::Timestamp;

/// Reloj de pared (`SystemTime`), con resolución de segundos.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
	fn now(&self) -> Timestamp {
		let secs = match SystemTime::now().duration_since(UNIX_EPOCH) {
			Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
			// Reloj anterior a la época: instante negativo.
			Err(before) => i64::try_from(before.duration().as_secs()).map_or(i64::MIN, |s| -s),
		};
		Timestamp::from_epoch_secs(secs)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// 2024-01-01T00:00:00Z.
	const EPOCH_2024: i64 = 1_704_067_200;

	#[test]
	fn returns_a_plausible_current_instant_that_does_not_go_backwards() {
		let clock: &dyn Clock = &SystemClock;
		let first = clock.now();
		assert!(first.epoch_secs() > EPOCH_2024);
		assert!(!clock.now().is_before(first));
	}
}
