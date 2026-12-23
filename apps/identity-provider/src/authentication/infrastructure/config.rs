//! Own configuration of the context, read from the environment. An error names
//! the variable, never its value.

use std::time::Duration;

use thiserror::Error;

use super::hibp_probe::{HibpLeakedPasswordProbe, InvalidProbeUrl};

/// Base URL of the leaked-password range API (FR-064, FR-065; decision 21).
/// Optional, `https` only: unset means no third party is ever called and only
/// the local list of `identity-and-accounts` checks.
pub const HIBP_URL_VAR: &str = "IDP_AUTHN_HIBP_URL";

/// Interval of the session maintenance (FR-053), in seconds.
pub const MAINTENANCE_INTERVAL_VAR: &str = "IDP_AUTHN_MAINTENANCE_INTERVAL_SECS";

/// Default of [`MAINTENANCE_INTERVAL_VAR`] (provisional: the SPEC names none).
pub const DEFAULT_MAINTENANCE_INTERVAL: Duration = Duration::from_secs(60);

/// A variable is present but cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AuthnConfigError {
	#[error("{HIBP_URL_VAR}: {0}")]
	LeakedPasswordUrl(#[source] InvalidProbeUrl),
	#[error("{MAINTENANCE_INTERVAL_VAR} is not a positive integer of seconds")]
	MaintenanceInterval,
}

#[derive(Debug, Clone)]
pub struct AuthnConfig {
	/// `None`: the leaked-password API is not configured.
	pub leaked_password_probe: Option<HibpLeakedPasswordProbe>,
	pub maintenance_interval: Duration,
}

impl AuthnConfig {
	/// Reads the variables with `lookup`; absent or blank takes the default.
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, AuthnConfigError> {
		let read = |name| {
			lookup(name)
				.map(|raw: String| raw.trim().to_owned())
				.filter(|raw| !raw.is_empty())
		};
		let leaked_password_probe = read(HIBP_URL_VAR)
			.map(|url| HibpLeakedPasswordProbe::new(&url))
			.transpose()
			.map_err(AuthnConfigError::LeakedPasswordUrl)?;
		let maintenance_interval = match read(MAINTENANCE_INTERVAL_VAR) {
			None => DEFAULT_MAINTENANCE_INTERVAL,
			Some(raw) => raw
				.parse::<u64>()
				.ok()
				.filter(|secs| *secs > 0)
				.map(Duration::from_secs)
				.ok_or(AuthnConfigError::MaintenanceInterval)?,
		};
		Ok(Self {
			leaked_password_probe,
			maintenance_interval,
		})
	}
}
