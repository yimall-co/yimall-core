//! Anti-Corruption Layer towards the password recovery side of
//! `identity-and-accounts` (BR-001, FR-038, FR-039, FR-059, FR-062, FR-063,
//! FR-066, FR-089, ADR-002). Own types: nothing of that context leaks into
//! this one. This context never stores a password nor reads a stored one: it
//! asks which account an address belongs to and hands over a new password that
//! the owner validates, hashes and keeps.
//!
//! Neither port reveals more than the recovery flow needs. In particular the
//! lookup gives the same answer for every account that cannot recover, so the
//! flow cannot tell a pending, a deleted, a deactivated or an unknown account
//! apart (FR-059, BR-012).

use async_trait::async_trait;

use crate::authentication::domain::{RequestContext, SecretText, Subject};

/// Result of looking an address up for the recovery (FR-038, FR-059).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryLookup {
	/// The address belongs to an active account: a code can be sent to it and a
	/// new password can be set.
	Recoverable { sub: Subject },
	/// No account can recover with this address: unknown or badly formed, a
	/// pending or deleted account, a deactivated one or one leaving. All alike.
	NotRecoverable,
	/// `identity-and-accounts` did not answer (FR-089): fail closed.
	Unavailable,
}

/// Looks an address up for the recovery. The identifier is what the user typed:
/// the owner of the accounts normalizes it.
#[async_trait]
pub trait RecoveryDirectory: Send + Sync {
	async fn find(&self, identifier: &str) -> RecoveryLookup;
}

/// A rule of the password policy (BR-010) a new password breaks. A leaked
/// password is not a rule: it has its own answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PasswordPolicyRule {
	/// Between 8 and 64 characters.
	Length,
	MissingUppercase,
	MissingLowercase,
	MissingDigit,
	MissingSymbol,
}

/// Result of setting a new password (FR-039, FR-066).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordChange {
	/// The password was replaced; the owner audited and published the change.
	Changed,
	/// The password breaks the policy: every broken rule, in a fixed order
	/// (FR-062). Never empty.
	PolicyViolation(Vec<PasswordPolicyRule>),
	/// The password is a known leaked one (FR-063).
	LeakedPassword,
	/// The account does not exist or cannot have its password set through the
	/// recovery.
	AccountNotEligible,
	/// `identity-and-accounts` (or its leaked-password check) did not answer
	/// (FR-065, FR-089): nothing was changed.
	Unavailable,
}

/// Sets the new password of an account that the recovery already verified.
#[async_trait]
pub trait PasswordSetter: Send + Sync {
	async fn set(
		&self,
		sub: &Subject,
		password: &SecretText,
		context: &RequestContext,
	) -> PasswordChange;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn RecoveryDirectory>();
		assert_send_sync::<dyn PasswordSetter>();
	}
}
