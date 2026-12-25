//! Reads without locks (ADR-002, CQRS-lite).

use async_trait::async_trait;

use crate::authorization::domain::{
	AccessToken, AttemptKey, ClientId, CodeHash, Jti, LogoutRequest, PendingAuthorizationRequest,
	PendingRequestHash, RefreshFamily, RefreshTokenHash, ScopeSet, SessionId, Subject, TokenFilter,
	TokenKind,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Page of the administration query (BR-028).
pub const ADMIN_PAGE_SIZE: usize = 100;

/// An active token or family, without its value or hash (FR-112).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSummary {
	pub identifier: String,
	/// `Access` or `Refresh` (a family).
	pub kind: TokenKind,
	pub client_id: ClientId,
	pub sub: String,
	pub scopes: ScopeSet,
	pub audience: Vec<String>,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenPage {
	/// Newest first, then by identifier.
	pub items: Vec<TokenSummary>,
	pub total: usize,
}

/// "Active" here means not revoked and not expired. The state of the client and
/// of the account is checked by the use case (FR-097, decision D-05).
#[async_trait]
pub trait TokenQueries: Send + Sync {
	/// The record of an access token, whatever its state.
	async fn access_token(&self, jti: &Jti) -> Result<Option<AccessToken>, DomainError>;
	/// The family of a refresh token hash, current or rotated.
	async fn family_of_token(
		&self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError>;
	/// FR-112, FR-124. `page` starts at 1.
	async fn active_tokens(
		&self,
		filter: &TokenFilter,
		page: u32,
		now: Timestamp,
	) -> Result<TokenPage, DomainError>;
	/// FR-141: each `client_id` with an active access token or family of `sub`.
	async fn active_client_ids(
		&self,
		sub: &Subject,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError>;
	/// The clients with something active, for the suspension sweep (D-05).
	async fn clients_with_active_tokens(
		&self,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError>;
}

/// Read of a pending request (for `authentication` and `consent-and-grants`).
#[async_trait]
pub trait PendingRequestQueries: Send + Sync {
	/// Alive and not completed, or `None`.
	async fn open_request(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError>;
	/// A logout alive and not answered, or `None`.
	async fn open_logout(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<LogoutRequest>, DomainError>;
}

/// Read of the block of a pair, before processing a request (FR-109).
#[async_trait]
pub trait TokenAttemptQueries: Send + Sync {
	async fn retry_after(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<i64>, DomainError>;
}

/// Who a code was issued for. These never change once it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeOwner {
	pub client_id: ClientId,
	pub sub: Subject,
	pub sid: SessionId,
}

/// Read of the immutable links of a code, so that the exchange can take its
/// issuance locks **before** locking the row of the code (decision D-13).
#[async_trait]
pub trait CodeQueries: Send + Sync {
	/// `None` when there is no such code, whatever its state otherwise.
	async fn code_owner(&self, hash: &CodeHash) -> Result<Option<CodeOwner>, DomainError>;
}
