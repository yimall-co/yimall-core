//! Anti-corruption port over `identity-and-accounts` (FR-080, FR-128).

use std::fmt;

use async_trait::async_trait;

use crate::authorization::domain::{AccountState, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStatus {
	Active,
	Inactive(AccountState),
}

/// The standard claims the account has. Personal data: never stored here and
/// redacted in `Debug`. The phone is never delivered (FR-085).
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileClaims {
	pub email: String,
	pub email_verified: bool,
	pub name: String,
	pub given_name: String,
	pub family_name: String,
	/// `YYYY-MM-DD`.
	pub birthdate: String,
	pub preferred_username: Option<String>,
	pub updated_at: Timestamp,
}

impl fmt::Debug for ProfileClaims {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("ProfileClaims(<redacted>)")
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
	pub sub: Subject,
	pub status: AccountStatus,
	pub claims: ProfileClaims,
}

impl Account {
	pub fn is_active(&self) -> bool {
		self.status == AccountStatus::Active
	}
}

#[async_trait]
pub trait AccountDirectory: Send + Sync {
	/// `None`: there is no usable account (unknown, pending or deleted); treat
	/// it as not active. Each call that finds one is audited by the owner, so
	/// ask once per operation.
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError>;
}
