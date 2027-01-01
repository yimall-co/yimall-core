//! ACL hacia `authorization`: el administrador se identifica con un access
//! token de este Identity Provider (FR-070, FR-096).

use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::{AdminError, AdministratorAuthentication};
use crate::client_registry::application::ports::{AdminAuthError, AdminAuthenticator};

/// Acepta el access token de una cuenta administradora activa con `mfa`.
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
	async fn authenticate(&self, authorization: Option<&str>) -> Result<(), AdminAuthError> {
		match self.administrators.authenticate(authorization).await {
			Ok(_) => Ok(()),
			Err(AdminError::Unauthenticated) => Err(AdminAuthError::Unauthenticated),
			Err(AdminError::MfaRequired) => Err(AdminAuthError::InsufficientUserAuthentication),
			Err(AdminError::Forbidden) => Err(AdminAuthError::Forbidden),
			// Las dos del medio no salen de una autenticación: se deniega.
			Err(AdminError::InvalidRequest | AdminError::NotFound | AdminError::Unavailable) => {
				Err(AdminAuthError::Unavailable)
			}
		}
	}
}
