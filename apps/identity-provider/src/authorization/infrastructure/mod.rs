//! Secondary adapters of `authorization`.

pub mod acl;
mod background;
mod client_jwks;
mod config;
mod deadline;
mod jose;
pub mod memory;
mod os_entropy;
pub mod postgres;
mod provisional_consent;
mod sign_in_screens;
mod system_clock;

pub use background::{AuthorizationBackground, spawn_authorization_maintenance};
pub use client_jwks::{CachingClientKeys, JWKS_REFRESH_SECS, JWKS_TTL_SECS};
pub use config::{
	DEFAULT_RESOURCE_SERVER_VAR, RESOURCE_SERVERS_VAR, ResourceCatalogConfigError,
	resource_catalog_from,
};
pub use deadline::{DEPENDENCY_TIMEOUT, Deadline};
pub use jose::{RustCryptoClientJose, a128cbc_hs256_encrypt};
pub use os_entropy::OsEntropy;
pub use provisional_consent::ProvisionalConsent;
pub use sign_in_screens::SignInScreens;
pub use system_clock::SystemClock;
