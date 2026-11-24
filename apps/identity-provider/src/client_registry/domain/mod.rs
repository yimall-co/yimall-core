//! Capa de dominio de `client-registry`.
//!
//! Solo depende de `std`, `url`, `thiserror` y el `shared_kernel`
//! (`serde_json` únicamente dentro del value object `Jwks`).

pub mod audit;
pub mod client;
pub mod initial_access_token;
mod registration_rate_limit;

pub use audit::*;
pub use client::*;
pub use initial_access_token::*;
pub use registration_rate_limit::RegistrationRateLimit;
