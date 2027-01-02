//! Adapter of the ACL ports towards `identity-and-accounts` (BR-001, FR-023,
//! FR-089, ADR-002). It uses only the public application API of that context
//! (`VerifyCredentials`, `ListSecondFactors`, `AccountQuery`) and translates its
//! answers into the own types of this one. `identity-and-accounts` already
//! audits and publishes the credential results (decision 3); nothing is
//! republished here.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authentication::application::ports::{
	AccountDirectory, AccountStanding, AccountSummary, DirectoryUnavailable, PasswordVerification,
	PasswordVerifier,
};
use crate::authentication::domain::{EmailAddress, RequestContext, SecretText, Subject};
use crate::identity_and_accounts::application::ports::AccountQuery;
use crate::identity_and_accounts::application::{
	CredentialsOutcome, ListSecondFactors, VerifyCredentials,
};
use crate::identity_and_accounts::domain as identity;

#[derive(Clone)]
pub struct IdentityAccountsAcl {
	credentials: VerifyCredentials,
	factors: ListSecondFactors,
	accounts: Arc<dyn AccountQuery>,
}

impl IdentityAccountsAcl {
	pub fn new(
		credentials: VerifyCredentials,
		factors: ListSecondFactors,
		accounts: Arc<dyn AccountQuery>,
	) -> Self {
		Self {
			credentials,
			factors,
			accounts,
		}
	}
}

/// The IP and the user agent travel to `identity-and-accounts` so its own
/// audit event carries them (it counts by `sub` and IP).
pub(super) fn identity_context(context: &RequestContext) -> identity::RequestContext {
	let mut translated = identity::RequestContext::none();
	if let Some(ip) = context.ip() {
		translated = translated.with_ip(identity::SourceIp::new(ip.addr()));
	}
	match context.user_agent() {
		Some(user_agent) => translated.with_user_agent(user_agent.as_str()),
		None => translated,
	}
}

fn standing_of(state: identity::AccountState) -> Option<AccountStanding> {
	match state {
		identity::AccountState::Active => Some(AccountStanding::Active),
		identity::AccountState::Deactivated | identity::AccountState::PendingDeletion => {
			Some(AccountStanding::Inactive)
		}
		// A pending or deleted account is never exposed (FR-024).
		identity::AccountState::Pending | identity::AccountState::Deleted => None,
	}
}

#[async_trait]
impl PasswordVerifier for IdentityAccountsAcl {
	async fn verify(
		&self,
		identifier: &str,
		password: &SecretText,
		context: &RequestContext,
	) -> PasswordVerification {
		let secret = identity::SecretText::new(password.expose());
		match self
			.credentials
			.execute_with_context(identifier, &secret, &identity_context(context))
			.await
		{
			Ok(CredentialsOutcome::Verified(verified)) => {
				let sub = Subject::restore(verified.sub.as_str());
				match (sub, standing_of(verified.state)) {
					(Ok(sub), Some(standing)) => PasswordVerification::Verified { sub, standing },
					// An account that should not authenticate is a rejection.
					(Ok(_), None) => PasswordVerification::Rejected,
					// A `sub` that is not a UUID v4 breaks the contract (OQ-001).
					(Err(_), _) => PasswordVerification::Unavailable,
				}
			}
			Ok(CredentialsOutcome::Rejected) => PasswordVerification::Rejected,
			Err(_) => PasswordVerification::Unavailable,
		}
	}
}

#[async_trait]
impl AccountDirectory for IdentityAccountsAcl {
	async fn find(&self, sub: &Subject) -> Result<Option<AccountSummary>, DirectoryUnavailable> {
		let Ok(id) = identity::AccountId::restore(sub.as_str()) else {
			return Ok(None);
		};
		let found = self
			.accounts
			.find_by_sub(&id)
			.await
			.map_err(|_| DirectoryUnavailable)?;
		let Some(view) = found else {
			return Ok(None);
		};
		let Some(standing) = standing_of(view.state) else {
			return Ok(None);
		};
		// The own address check is more conservative than the one of identity:
		// an address it cannot read breaks the contract (fail closed).
		let email =
			EmailAddress::parse(view.claims.email.as_str()).map_err(|_| DirectoryUnavailable)?;
		Ok(Some(AccountSummary {
			sub: sub.clone(),
			email,
			standing,
			password_changed_at: view.password_changed_at,
		}))
	}

	async fn has_second_factor(&self, sub: &Subject) -> Result<bool, DirectoryUnavailable> {
		let id = identity::AccountId::restore(sub.as_str()).map_err(|_| DirectoryUnavailable)?;
		self.factors
			.execute(&id)
			.await
			.map(|kinds| !kinds.is_empty())
			.map_err(|_| DirectoryUnavailable)
	}
}
