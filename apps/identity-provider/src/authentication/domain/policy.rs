//! Session lifetime and capacity rules (BR-006, BR-007, FR-048, FR-049).

use crate::shared_kernel::Timestamp;

/// A browser has at most 5 valid sessions (BR-007, FR-050).
pub const MAX_SESSIONS_PER_BROWSER: usize = 5;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Idle and absolute lifetime of a session (BR-006). A session is expired
/// when more than `idle_secs` passed since its last use or more than
/// `absolute_secs` since its creation; the exact limit instant is still valid
/// (US-006: "30 minutos y 1 segundo" is expired).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPolicy {
	idle_secs: i64,
	absolute_secs: i64,
}

impl SessionPolicy {
	/// Without "remember me": 30 minutes idle, 12 hours absolute.
	const STANDARD: Self = Self {
		idle_secs: 30 * MINUTE,
		absolute_secs: 12 * HOUR,
	};
	/// With "remember me": 7 days idle, 30 days absolute.
	const REMEMBERED: Self = Self {
		idle_secs: 7 * DAY,
		absolute_secs: 30 * DAY,
	};

	pub fn for_remember(remember: bool) -> Self {
		if remember {
			Self::REMEMBERED
		} else {
			Self::STANDARD
		}
	}

	pub fn idle_secs(&self) -> i64 {
		self.idle_secs
	}

	pub fn absolute_secs(&self) -> i64 {
		self.absolute_secs
	}

	/// The earlier of the two limits: when the session stops being valid.
	pub fn deadline(&self, created_at: Timestamp, last_seen_at: Timestamp) -> Timestamp {
		let idle = last_seen_at.plus_secs(self.idle_secs);
		let absolute = created_at.plus_secs(self.absolute_secs);
		if idle.is_before(absolute) {
			idle
		} else {
			absolute
		}
	}

	pub fn is_expired(
		&self,
		created_at: Timestamp,
		last_seen_at: Timestamp,
		now: Timestamp,
	) -> bool {
		now.is_after(self.deadline(created_at, last_seen_at))
	}

	/// May the browser open one more session given its current valid ones?
	pub fn has_room_for_another(valid_in_browser: usize) -> bool {
		valid_in_browser < MAX_SESSIONS_PER_BROWSER
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T0: i64 = 1_796_896_800;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + offset)
	}

	// FR-048 / US-006 examples without "remember me"
	#[test]
	fn the_standard_policy_expires_after_30_minutes_idle_or_12_hours_absolute() {
		let policy = SessionPolicy::for_remember(false);
		assert_eq!(
			(policy.idle_secs(), policy.absolute_secs()),
			(1_800, 43_200)
		);
		let created = at(0);
		// created 2 h ago, last used 29 min ago: valid
		assert!(!policy.is_expired(created, at(2 * HOUR - 29 * MINUTE), at(2 * HOUR)));
		// last used 30 min and 1 s ago: expired
		assert!(policy.is_expired(created, at(2 * HOUR - 30 * MINUTE - 1), at(2 * HOUR)));
		// exactly 30 minutes is still valid
		assert!(!policy.is_expired(created, at(2 * HOUR - 30 * MINUTE), at(2 * HOUR)));
		// created 12 h and 1 s ago, used 1 minute ago: expired
		assert!(policy.is_expired(created, at(12 * HOUR + 1 - MINUTE), at(12 * HOUR + 1)));
		assert!(!policy.is_expired(created, at(12 * HOUR - MINUTE), at(12 * HOUR)));
	}

	// FR-049 / US-006 examples with "remember me"
	#[test]
	fn the_remembered_policy_expires_after_7_days_idle_or_30_days_absolute() {
		let policy = SessionPolicy::for_remember(true);
		assert_eq!(
			(policy.idle_secs(), policy.absolute_secs()),
			(604_800, 2_592_000)
		);
		let created = at(0);
		let now = at(10 * DAY);
		assert!(!policy.is_expired(created, now.plus_secs(-6 * DAY), now));
		assert!(policy.is_expired(created, now.plus_secs(-7 * DAY - MINUTE), now));
		let late = at(30 * DAY + MINUTE);
		assert!(policy.is_expired(created, late.plus_secs(-HOUR), late));
	}

	#[test]
	fn the_deadline_is_the_earlier_of_both_limits() {
		let policy = SessionPolicy::for_remember(false);
		assert_eq!(policy.deadline(at(0), at(60)), at(60 + 30 * MINUTE));
		// near the absolute limit the absolute one wins
		assert_eq!(policy.deadline(at(0), at(12 * HOUR - 60)), at(12 * HOUR));
	}

	// BR-007
	#[test]
	fn a_browser_holds_at_most_five_valid_sessions() {
		assert_eq!(MAX_SESSIONS_PER_BROWSER, 5);
		assert!(SessionPolicy::has_room_for_another(4));
		assert!(!SessionPolicy::has_room_for_another(5));
		assert!(!SessionPolicy::has_room_for_another(6));
	}
}
