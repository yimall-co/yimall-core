//! Wall clock with a resolution of seconds.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::consent_and_grants::application::ports::Clock;
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
	fn now(&self) -> Timestamp {
		// A clock before the epoch is broken: the largest instant expires
		// everything (fail closed).
		let secs = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(i64::MAX, |elapsed| {
				i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
			});
		Timestamp::from_epoch_secs(secs)
	}
}
