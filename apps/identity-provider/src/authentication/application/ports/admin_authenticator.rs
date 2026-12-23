//! ACL that authenticates the administrator of this context's API (FR-087,
//! FR-088, FR-102, BR-022, BR-033).
//!
//! Own port of `authentication`: it shares no types with other contexts
//! (ADR-002).

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::AdministratorId;

/// Who the authenticated administrator is (actor of the audit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminIdentity {
	id: AdministratorId,
}

impl AdminIdentity {
	pub fn new(id: AdministratorId) -> Self {
		Self { id }
	}

	pub fn id(&self) -> &AdministratorId {
		&self.id
	}
}

/// Why the caller was not authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdminAuthError {
	/// Missing or invalid credential (FR-088): 401 `unauthenticated`.
	#[error("not authenticated")]
	Unauthenticated,
	/// Valid administrator without `acr` `mfa` (FR-102, RFC 9470): 401
	/// `insufficient_user_authentication` with `acr_values="mfa"`.
	#[error("insufficient authentication: mfa required")]
	InsufficientUserAuthentication,
	/// Authenticated account that is not an administrator (FR-088): 403.
	#[error("not an administrator")]
	Forbidden,
	/// The dependency did not answer: the operation is not executed (fail
	/// closed).
	#[error("the authentication dependency is unavailable")]
	Unavailable,
}

/// Authenticates the administrator. Receives the raw `Authorization` header
/// value (or `None`). The application rejects the operation without running it
/// if the result is an error.
#[async_trait]
pub trait AdminAuthenticator: Send + Sync {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AdminAuthenticator>();
	}

	#[test]
	fn the_identity_exposes_the_administrator_id() {
		let id = AdministratorId::parse("admin-1").unwrap();
		assert_eq!(AdminIdentity::new(id.clone()).id(), &id);
	}
}
