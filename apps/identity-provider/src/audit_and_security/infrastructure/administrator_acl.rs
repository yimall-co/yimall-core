//! ACL hacia `authorization`: el administrador se identifica con un access
//! token de este Identity Provider (FR-008, FR-083).

use std::sync::Arc;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use crate::audit_and_security::domain::AdministratorId;
use crate::authorization::application::{AdminError, AdministratorAuthentication};

/// Acepta el access token de una cuenta administradora activa con `mfa`; su
/// `sub` es el actor de la auditoría.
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
			// Las demás no salen de una autenticación: se deniega.
			Err(AdminError::InvalidRequest | AdminError::NotFound | AdminError::Unavailable) => {
				Err(AdminAuthError::Unavailable)
			}
		}
	}
}
