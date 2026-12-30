//! ACL hacia `authorization`: el administrador se identifica con un access
//! token de este Identity Provider (FR-070, FR-096).

use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::{AdminError, AdministratorAuthentication};
use crate::client_registry::application::ports::{AdminAuthError, AdminAuthenticator};

/// Acepta el token estático provisional (D-19) y, si no lo es, un access
/// token de una cuenta administradora activa con `mfa`.
///
/// El token estático se conserva mientras no haya forma de crear la primera
/// cuenta administradora; retirarlo es sustituir `provisional`.
pub struct AccessTokenAdminAuthenticator {
	provisional: Arc<dyn AdminAuthenticator>,
	administrators: AdministratorAuthentication,
}

impl AccessTokenAdminAuthenticator {
	pub fn new(
		provisional: Arc<dyn AdminAuthenticator>,
		administrators: AdministratorAuthentication,
	) -> Self {
		Self {
			provisional,
			administrators,
		}
	}
}

#[async_trait]
impl AdminAuthenticator for AccessTokenAdminAuthenticator {
	async fn authenticate(&self, authorization: Option<&str>) -> Result<(), AdminAuthError> {
		match self.provisional.authenticate(authorization).await {
			Err(AdminAuthError::Unauthenticated) => {}
			decided => return decided,
		}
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
