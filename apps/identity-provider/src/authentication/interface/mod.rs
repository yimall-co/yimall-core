//! Primary adapters of `authentication`.
//!
//! - HTTP (axum), in [`http`]: T-01 delivers only the foundation, that is the
//!   common security headers and `no-store` for every response. The business
//!   routes arrive with the following tasks.

pub mod http;
