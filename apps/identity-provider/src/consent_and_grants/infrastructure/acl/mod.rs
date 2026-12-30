//! Anti-corruption adapters over the in-process use cases of other contexts.
//! Their types stop here and no schema is crossed (ADR-002).

mod authentication;
mod authorization;
mod client_registry;

pub use authentication::AuthenticationSessions;
pub use authorization::{AuthorizationAccess, AuthorizationRequests, AuthorizationTokens};
pub use client_registry::ClientRegistryDirectory;
