//! In-memory adapters: development without a database and tests.

mod housekeeping;
mod manual_clock;
mod queries;
mod repositories;
mod store;

pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
