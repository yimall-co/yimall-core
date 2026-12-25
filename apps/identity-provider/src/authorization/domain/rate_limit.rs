//! Limit of failed attempts at the token endpoint (BR-018, FR-109).

use std::net::IpAddr;

use crate::shared_kernel::Timestamp;

pub const MAX_FAILURES: usize = 10;
pub const FAILURE_WINDOW_SECS: i64 = 300;
/// Length of the block and value of `Retry-After`.
pub const BLOCK_SECS: i64 = 300;

/// The pair (received `client_id`, IP). The `client_id` is whatever the
/// request claimed, cut to 128 characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttemptKey {
	client_id: String,
	ip: IpAddr,
}

impl AttemptKey {
	pub fn new(client_id: &str, ip: IpAddr) -> Self {
		Self {
			client_id: client_id.chars().take(128).collect(),
			ip: ip.to_canonical(),
		}
	}

	pub fn client_id(&self) -> &str {
		&self.client_id
	}

	pub fn ip(&self) -> IpAddr {
		self.ip
	}
}

/// Counter of `invalid_client` and `invalid_grant` answers of a pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenAttempts {
	key: AttemptKey,
	failures: Vec<Timestamp>,
	blocked_until: Option<Timestamp>,
}

impl TokenAttempts {
	pub fn new(key: AttemptKey) -> Self {
		Self::restore(key, Vec::new(), None)
	}

	pub fn restore(
		key: AttemptKey,
		failures: Vec<Timestamp>,
		blocked_until: Option<Timestamp>,
	) -> Self {
		Self {
			key,
			failures,
			blocked_until,
		}
	}

	/// Counts one failure; `true` if it starts a block.
	pub fn record_failure(&mut self, now: Timestamp) -> bool {
		let since = now.plus_secs(-FAILURE_WINDOW_SECS);
		self.failures.retain(|at| !at.is_before(since));
		self.failures.push(now);
		if self.failures.len() < MAX_FAILURES {
			return false;
		}
		self.failures.clear();
		self.blocked_until = Some(now.plus_secs(BLOCK_SECS));
		true
	}

	/// The `Retry-After` while the pair is blocked.
	pub fn retry_after(&self, now: Timestamp) -> Option<i64> {
		self.blocked_until
			.filter(|until| now.is_before(*until))
			.map(|_| BLOCK_SECS)
	}

	pub fn key(&self) -> &AttemptKey {
		&self.key
	}

	pub fn failures(&self) -> &[Timestamp] {
		&self.failures
	}

	pub fn blocked_until(&self) -> Option<Timestamp> {
		self.blocked_until
	}
}
