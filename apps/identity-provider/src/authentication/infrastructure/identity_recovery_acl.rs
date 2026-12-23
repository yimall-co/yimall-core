//! Adapter of the password recovery ACL towards `identity-and-accounts`
//! (BR-001, FR-038, FR-039, FR-059, FR-062, FR-063, FR-066, FR-089, ADR-002).
//! It uses only the public application API of that context
//! (`FindAccountByEmail`, `SetPassword`) and translates its answers into the
//! own types of this one. `identity-and-accounts` already audits and publishes
//! the change (`password_reset`, decision 5); nothing is republished here.

use async_trait::async_trait;

use super::identity_acl::identity_context;
use crate::authentication::application::ports::{
	PasswordChange, PasswordPolicyRule, PasswordSetter, RecoveryDirectory, RecoveryLookup,
};
use crate::authentication::domain::{RequestContext, SecretText, Subject};
use crate::identity_and_accounts::application::{
	FindAccountByEmail, SetPassword, SetPasswordOutcome,
};
use crate::identity_and_accounts::domain as identity;

#[derive(Clone)]
pub struct IdentityRecoveryAcl {
	find: FindAccountByEmail,
	set: SetPassword,
}

impl IdentityRecoveryAcl {
	pub fn new(find: FindAccountByEmail, set: SetPassword) -> Self {
		Self { find, set }
	}
}

fn rule_of(rule: identity::PasswordRule) -> Option<PasswordPolicyRule> {
	match rule {
		identity::PasswordRule::Length => Some(PasswordPolicyRule::Length),
		identity::PasswordRule::MissingUppercase => Some(PasswordPolicyRule::MissingUppercase),
		identity::PasswordRule::MissingLowercase => Some(PasswordPolicyRule::MissingLowercase),
		identity::PasswordRule::MissingDigit => Some(PasswordPolicyRule::MissingDigit),
		identity::PasswordRule::MissingSymbol => Some(PasswordPolicyRule::MissingSymbol),
		// Not a policy rule here: it is its own answer.
		identity::PasswordRule::Leaked => None,
	}
}

#[async_trait]
impl RecoveryDirectory for IdentityRecoveryAcl {
	async fn find(&self, identifier: &str) -> RecoveryLookup {
		match self.find.execute(identifier).await {
			Ok(Some(account)) if account.can_recover => {
				match Subject::restore(account.sub.as_str()) {
					Ok(sub) => RecoveryLookup::Recoverable { sub },
					// A `sub` that is not a UUID v4 breaks the contract (OQ-001).
					Err(_) => RecoveryLookup::Unavailable,
				}
			}
			Ok(_) => RecoveryLookup::NotRecoverable,
			Err(_) => RecoveryLookup::Unavailable,
		}
	}
}

#[async_trait]
impl PasswordSetter for IdentityRecoveryAcl {
	async fn set(
		&self,
		sub: &Subject,
		password: &SecretText,
		context: &RequestContext,
	) -> PasswordChange {
		let Ok(account) = identity::AccountId::restore(sub.as_str()) else {
			return PasswordChange::Unavailable;
		};
		let secret = identity::SecretText::new(password.expose());
		match self
			.set
			.execute_with_context(&account, &secret, &identity_context(context))
			.await
		{
			Ok(SetPasswordOutcome::Changed) => PasswordChange::Changed,
			Ok(SetPasswordOutcome::PolicyViolation(rejection)) => {
				let rules: Vec<PasswordPolicyRule> = rejection
					.rules()
					.iter()
					.copied()
					.filter_map(rule_of)
					.collect();
				if rules.is_empty() {
					// The owner answered with a rule this context does not know:
					// the contract is broken, fail closed.
					PasswordChange::Unavailable
				} else {
					PasswordChange::PolicyViolation(rules)
				}
			}
			Ok(SetPasswordOutcome::LeakedPassword) => PasswordChange::LeakedPassword,
			Ok(SetPasswordOutcome::NotEligible) => PasswordChange::AccountNotEligible,
			Err(_) => PasswordChange::Unavailable,
		}
	}
}
