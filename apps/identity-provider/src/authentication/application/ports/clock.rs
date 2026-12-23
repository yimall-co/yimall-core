//! Clock port.

use crate::shared_kernel::Timestamp;

/// Time source. The domain never reads the system clock: the application asks
/// this port for the instant.
pub trait Clock: Send + Sync {
	fn now(&self) -> Timestamp;
}
