//! ACL over `authorization`: the administrator is identified by an access
//! token of this Identity Provider (FR-088, FR-102).

use std::sync::Arc;

use async_trait::async_trait;

use crate::authentication::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use crate::authentication::domain::AdministratorId;
use crate::authorization::application::{AdminError, AdministratorAuthentication};

/// Accepts the access token of an active administrator account with `mfa`; its
/// `sub` is the actor of the audit.
pub struct AccessTokenAdminAuthenticator {
	administrators: Arc<AdministratorAuthentication>,
}

impl AccessTokenAdminAuthenticator {
	pub fn new(administrators: Arc<AdministratorAuthentication>) -> Self {
		Self { administrators }
	}
}

#[async_trait]
impl AdminAuthenticator for AccessTokenAdminAuthenticator {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		match self.administrators.authenticate(authorization).await {
			Ok(sub) => AdministratorId::parse(sub.as_str())
				.map(AdminIdentity::new)
				.map_err(|_| AdminAuthError::Unavailable),
			Err(AdminError::Unauthenticated) => Err(AdminAuthError::Unauthenticated),
			Err(AdminError::MfaRequired) => Err(AdminAuthError::InsufficientUserAuthentication),
			Err(AdminError::Forbidden) => Err(AdminAuthError::Forbidden),
			// The others do not come from an authentication: denied.
			Err(AdminError::InvalidRequest | AdminError::NotFound | AdminError::Unavailable) => {
				Err(AdminAuthError::Unavailable)
			}
		}
	}
}
