//! Who operates an administration API with an access token (FR-114, FR-130).

use std::sync::Arc;

use super::ports::{AdministratorDirectory, AdministratorStatus};
use super::{AdminError, Introspection};
use crate::authorization::domain::{Subject, TokenSubject};

/// The SPEC names no audience or scope for the administration API: the token
/// must be directed to the issuer (as for userinfo, FR-081), so one handed to
/// a resource server without `openid` cannot be replayed here.
pub struct AdministratorAuthentication {
	introspection: Arc<Introspection>,
	administrators: Arc<dyn AdministratorDirectory>,
}

impl AdministratorAuthentication {
	pub fn new(
		introspection: Arc<Introspection>,
		administrators: Arc<dyn AdministratorDirectory>,
	) -> Self {
		Self {
			introspection,
			administrators,
		}
	}

	/// The administrator behind the `Authorization` header.
	pub async fn authenticate(&self, authorization: Option<&str>) -> Result<Subject, AdminError> {
		let token = authorization
			.and_then(|header| header.split_once(' '))
			.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
			.map(|(_, token)| token.trim())
			.ok_or(AdminError::Unauthenticated)?;
		let active = self
			.introspection
			.internal(token)
			.await?
			.ok_or(AdminError::Unauthenticated)?;
		// A client on its own is authenticated and is nobody's account.
		let TokenSubject::User(sub) = active.subject else {
			return Err(AdminError::Forbidden);
		};
		if !active.audience.contains(&active.issuer) {
			return Err(AdminError::Unauthenticated);
		}
		let acr = active.acr.ok_or(AdminError::Unauthenticated)?;
		match self.administrators.check(&sub, acr).await? {
			AdministratorStatus::Administrator => Ok(sub),
			AdministratorStatus::MfaRequired => Err(AdminError::MfaRequired),
			AdministratorStatus::NotAdministrator => Err(AdminError::Forbidden),
		}
	}
}
