//! Núcleo compartido: solo lo que necesitan todos los bounded contexts.

mod bearer;
mod constant_time;
mod error;
pub mod security_headers;
mod timestamp;

pub use bearer::bearer_token;
pub use constant_time::constant_time_eq;
pub use error::{ArgumentKind, DomainError};
pub use timestamp::Timestamp;
