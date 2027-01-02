//! Anti-Corruption Layer towards `identity-and-accounts` (BR-001, FR-023,
//! FR-025, FR-089, ADR-002). Own types: nothing of that context leaks into the
//! application layer of this one.

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::{EmailAddress, RequestContext, SecretText, Subject};
use crate::shared_kernel::Timestamp;

/// Whether an account can authenticate. `Inactive` covers the deactivated and
/// the pending-deletion accounts (FR-025); a pending or deleted account is
/// never exposed by this ACL (FR-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStanding {
	Active,
	Inactive,
}

/// Result of checking an identifier and a password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordVerification {
	/// The password is correct for that account.
	Verified {
		sub: Subject,
		standing: AccountStanding,
	},
	/// Unknown account, pending account or wrong password: all alike (FR-024).
	Rejected,
	/// `identity-and-accounts` did not answer (FR-089): fail closed.
	Unavailable,
}

/// Checks identifier and password (FR-023). The implementation delegates the
/// lookup and the check; this context never sees the stored credential.
#[async_trait]
pub trait PasswordVerifier: Send + Sync {
	async fn verify(
		&self,
		identifier: &str,
		password: &SecretText,
		context: &RequestContext,
	) -> PasswordVerification;
}

/// What this context shows of an account in the account selection and in the
/// prefilled login (FR-010, FR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSummary {
	pub sub: Subject,
	pub email: EmailAddress,
	pub standing: AccountStanding,
	/// The last password change, if there was one.
	pub password_changed_at: Option<Timestamp>,
}

impl AccountSummary {
	/// Was the password changed since `at`? Instants are whole seconds: the
	/// same one counts as changed, since which came first is not known.
	pub fn password_changed_since(&self, at: Timestamp) -> bool {
		self.password_changed_at
			.is_some_and(|changed| !changed.is_before(at))
	}
}

/// `identity-and-accounts` did not answer (FR-089).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("identity-and-accounts did not answer")]
pub struct DirectoryUnavailable;

/// Read-only queries about an account by `sub`.
#[async_trait]
pub trait AccountDirectory: Send + Sync {
	/// The account, or `None` if it does not exist or is not usable (pending or
	/// deleted).
	async fn find(&self, sub: &Subject) -> Result<Option<AccountSummary>, DirectoryUnavailable>;

	/// Does the account have at least one enrolled second factor (BR-004)?
	async fn has_second_factor(&self, sub: &Subject) -> Result<bool, DirectoryUnavailable>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn PasswordVerifier>();
		assert_send_sync::<dyn AccountDirectory>();
	}
}
