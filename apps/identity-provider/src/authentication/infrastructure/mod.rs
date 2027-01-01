//! Adapters of `authentication`: they implement the ports of the application
//! and domain layers. No business rules.

mod adapters;
pub mod admin_auth;
pub mod administrator_acl;
mod argon2_code_hasher;
mod authorization_acl;
mod background;
mod config;
mod dev_email_sender;
mod hibp_probe;
mod identity_acl;
mod identity_factors_acl;
mod identity_recovery_acl;
pub mod memory;
pub mod postgres;
mod smtp_email_sender;
mod system_clock;

pub use adapters::AuthenticationAdapters;
pub use admin_auth::StaticTokenAdminAuthenticator;
pub use argon2_code_hasher::Argon2idCodeHasher;
pub use authorization_acl::AuthorizationAcl;
pub use background::{AuthnBackground, spawn_session_maintenance};
pub use config::{
	AuthnConfig, AuthnConfigError, DEFAULT_MAINTENANCE_INTERVAL, HIBP_URL_VAR,
	MAINTENANCE_INTERVAL_VAR,
};
pub use dev_email_sender::DevEmailSender;
pub use hibp_probe::{HibpLeakedPasswordProbe, InvalidProbeUrl, PROBE_TIMEOUT};
pub use identity_acl::IdentityAccountsAcl;
pub use identity_factors_acl::{IdentityFactorUseCases, IdentitySecondFactorsAcl};
pub use identity_recovery_acl::IdentityRecoveryAcl;
pub use smtp_email_sender::SmtpEmailSender;
pub use system_clock::SystemClock;
