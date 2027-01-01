//! Who calls the APIs, from the `Authorization` header (BR-012, BR-013).

use async_trait::async_trait;

use crate::consent_and_grants::domain::{ClientId, Subject};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessError {
	/// Missing or inactive access token, or an account that is not active.
	Unauthenticated,
	/// An administrator without `acr` `mfa`.
	MfaRequired,
	/// The account is not an administrator.
	Forbidden,
	/// Nothing is known about the token or the account.
	Unavailable,
}

#[async_trait]
pub trait AccessControl: Send + Sync {
	/// The active account behind the token (FR-026, FR-027) and the client
	/// the token was issued to (FR-057).
	async fn user(&self, authorization: Option<&str>) -> Result<(Subject, ClientId), AccessError>;

	/// The active administrator, with `mfa`, behind the token (FR-034).
	async fn administrator(&self, authorization: Option<&str>) -> Result<Subject, AccessError>;
}
