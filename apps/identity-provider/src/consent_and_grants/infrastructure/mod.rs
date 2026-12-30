//! Secondary adapters of `consent-and-grants`.

pub mod acl;
mod background;
mod deadline;
pub mod memory;
mod os_entropy;
pub mod postgres;
mod system_clock;

pub use background::{ConsentBackground, PURGE_INTERVAL, spawn_consent_maintenance};
pub use deadline::{DEPENDENCY_TIMEOUT, Deadline};
pub use os_entropy::OsEntropy;
pub use system_clock::SystemClock;
