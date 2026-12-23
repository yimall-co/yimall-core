//! In-memory adapters for tests and development.
//!
//! `InMemoryStore` keeps the state behind an `Arc` (cloning it shares the
//! state) and implements `UnitOfWork` and `SessionQueries`. A transaction takes
//! an asynchronous lock when it starts; dropping it without committing is the
//! rollback.

mod authorization;
mod manual_clock;
mod repositories;
mod store;

pub use authorization::{InMemoryAuthorization, PENDING_REQUEST_TTL_SECS};
pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
