//! `identity-and-accounts`: `QueryAccount` (FR-046 to FR-048 of that
//! context; the query audits every account it returns) and
//! `CheckAdministrator` (FR-062, FR-095 of that context).

use async_trait::async_trait;

use crate::authorization::application::ports::{
	Account, AccountDirectory, AccountStatus, AdministratorDirectory, AdministratorStatus,
	ProfileClaims,
};
use crate::authorization::domain::{AccountState, Acr, Subject};
use crate::identity_and_accounts::application::ports::AccountView;
use crate::identity_and_accounts::application::{CheckAdministrator, QueryAccount};
use crate::identity_and_accounts::domain::{
	self as identity, AccountId, AdministratorCheck, AuthenticationLevel,
};
use crate::shared_kernel::DomainError;

pub struct IdentityAccounts(QueryAccount);

impl IdentityAccounts {
	pub fn new(query: QueryAccount) -> Self {
		Self(query)
	}
}

/// `None` for an account that does not exist for this context.
fn translate(sub: &Subject, view: AccountView) -> Option<Account> {
	let status = match view.state {
		identity::AccountState::Active => AccountStatus::Active,
		identity::AccountState::Deactivated => AccountStatus::Inactive(AccountState::Deactivated),
		identity::AccountState::PendingDeletion => {
			AccountStatus::Inactive(AccountState::PendingDeletion)
		}
		identity::AccountState::Deleted => AccountStatus::Inactive(AccountState::Deleted),
		identity::AccountState::Pending => return None,
	};
	let claims = view.claims;
	Some(Account {
		sub: sub.clone(),
		status,
		claims: ProfileClaims {
			email: claims.email.as_str().to_owned(),
			email_verified: claims.email_verified,
			name: claims.name(),
			given_name: claims.given_name.as_str().to_owned(),
			family_name: claims.family_name.as_str().to_owned(),
			birthdate: claims.birthdate.date().to_iso(),
			preferred_username: claims
				.preferred_username
				.map(|alias| alias.as_str().to_owned()),
			updated_at: claims.updated_at,
		},
	})
}

#[async_trait]
impl AccountDirectory for IdentityAccounts {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
		let id = AccountId::restore(sub.as_str())
			.map_err(|_| DomainError::unavailable("sub is not an account identifier"))?;
		let view = self
			.0
			.execute(&id)
			.await
			.map_err(|_| DomainError::unavailable("identity-and-accounts did not answer"))?;
		Ok(view.and_then(|view| translate(sub, view)))
	}
}

pub struct IdentityAdministrators(CheckAdministrator);

impl IdentityAdministrators {
	pub fn new(check: CheckAdministrator) -> Self {
		Self(check)
	}
}

#[async_trait]
impl AdministratorDirectory for IdentityAdministrators {
	async fn check(&self, sub: &Subject, acr: Acr) -> Result<AdministratorStatus, DomainError> {
		let id = AccountId::restore(sub.as_str())
			.map_err(|_| DomainError::unavailable("sub is not an account identifier"))?;
		let level = match acr {
			Acr::Mfa => AuthenticationLevel::MultiFactor,
			Acr::Pwd => AuthenticationLevel::Password,
		};
		let check = self
			.0
			.execute(&id, level)
			.await
			.map_err(|_| DomainError::unavailable("identity-and-accounts did not answer"))?;
		Ok(match check {
			AdministratorCheck::Administrator => AdministratorStatus::Administrator,
			AdministratorCheck::MfaRequired => AdministratorStatus::MfaRequired,
			AdministratorCheck::NotAdministrator => AdministratorStatus::NotAdministrator,
		})
	}
}
