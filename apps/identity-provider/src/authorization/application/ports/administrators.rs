//! Anti-corruption port over the administrator check of
//! `identity-and-accounts` (FR-062 and FR-095 of that context, BR-021).

use async_trait::async_trait;

use crate::authorization::domain::{Acr, Subject};
use crate::shared_kernel::DomainError;

/// Whether the owner of a token may operate the administration API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdministratorStatus {
	/// Active account with the `admin` role and `acr` `mfa`.
	Administrator,
	/// Active administrator that authenticated without `mfa` (FR-130).
	MfaRequired,
	NotAdministrator,
}

#[async_trait]
pub trait AdministratorDirectory: Send + Sync {
	/// Asked at every request: taking the role away applies to tokens already
	/// issued. An error means nothing is known.
	async fn check(&self, sub: &Subject, acr: Acr) -> Result<AdministratorStatus, DomainError>;
}
