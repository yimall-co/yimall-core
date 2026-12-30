//! `authorization`: the pending request the screen works on, the way back of
//! the browser and the revocation of tokens.

use async_trait::async_trait;

use crate::consent_and_grants::domain::{
	ClientId, GrantKey, Permissions, RequestId, RevocationCause, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// FR-010.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRequest {
	/// `None` until `authentication` delivers a user.
	pub sub: Option<Subject>,
	pub client_id: ClientId,
	pub requested: Permissions,
	/// `prompt` includes `consent`.
	pub prompt_consent: bool,
	pub expires_at: Timestamp,
}

#[async_trait]
pub trait PendingRequests: Send + Sync {
	/// `None` if it does not exist, expired or was already answered.
	async fn find(&self, id: &RequestId) -> Result<Option<PendingRequest>, DomainError>;

	/// Where the browser goes once there is a result (FR-019, FR-020).
	fn return_location(&self, id: &RequestId) -> String;

	/// Where `authorization` asks for the decision again.
	fn decide_again_location(&self, id: &RequestId) -> String;
}

/// FR-035: revokes every access token and refresh token family of the pair.
/// It must be idempotent: the notice is delivered at least once.
#[async_trait]
pub trait TokenRevocation: Send + Sync {
	async fn grant_revoked(
		&self,
		grant: &GrantKey,
		cause: RevocationCause,
	) -> Result<(), DomainError>;
}
