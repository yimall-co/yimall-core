//! Read side of the lockout (CQRS-lite, ADR-002): looking up a block takes no
//! lock and sees the committed state.

use async_trait::async_trait;

use crate::authentication::domain::AttemptKey;
use crate::shared_kernel::{DomainError, Timestamp};

#[async_trait]
pub trait LockoutQueries: Send + Sync {
	/// When the block of the pair ends, if it is blocked at `now` (FR-071).
	/// A block that already ended is `None`.
	async fn blocked_until(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<Timestamp>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn LockoutQueries>();
	}
}
