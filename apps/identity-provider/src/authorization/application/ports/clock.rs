//! Time source.

use crate::shared_kernel::Timestamp;

pub trait Clock: Send + Sync {
	fn now(&self) -> Timestamp;
}
