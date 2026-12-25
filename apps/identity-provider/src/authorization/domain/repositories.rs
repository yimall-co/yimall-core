//! Write repositories (CQRS-lite). Each `find_*_for_update` locks what it
//! returns until the transaction ends; reads without mutation use the query
//! ports of the application (ADR-002).
//!
//! A bulk revocation locks codes first, then families, then access tokens: it
//! then waits for an exchange or a rotation in progress and sees what that
//! one issued, and two transactions cannot lock each other out.

use async_trait::async_trait;

use super::{
	AccessToken, AttemptKey, AuditEvent, AuthorizationCode, CodeHash, FamilyId, Jti, LogoutRequest,
	PendingAuthorizationRequest, PendingRequestHash, RefreshFamily, RefreshTokenHash,
	RevocationScope, TokenAttempts, UsedAssertion,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[async_trait]
pub trait PendingRequestRepository: Send {
	async fn insert(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError>;
	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError>;
	async fn save(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError>;
}

#[async_trait]
pub trait LogoutRequestRepository: Send {
	async fn insert(&mut self, request: &LogoutRequest) -> Result<(), DomainError>;
	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<LogoutRequest>, DomainError>;
	async fn save(&mut self, request: &LogoutRequest) -> Result<(), DomainError>;
}

#[async_trait]
pub trait AuthorizationCodeRepository: Send {
	async fn insert(&mut self, code: &AuthorizationCode) -> Result<(), DomainError>;
	async fn find_for_update(
		&mut self,
		hash: &CodeHash,
	) -> Result<Option<AuthorizationCode>, DomainError>;
	/// The codes of `scope` not yet redeemed, revoked or expired: a bulk
	/// revocation closes them too, or they would still produce tokens.
	async fn find_redeemable_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AuthorizationCode>, DomainError>;
	async fn save(&mut self, code: &AuthorizationCode) -> Result<(), DomainError>;
}

#[async_trait]
pub trait AccessTokenRepository: Send {
	async fn insert(&mut self, token: &AccessToken) -> Result<(), DomainError>;
	async fn find_for_update(&mut self, jti: &Jti) -> Result<Option<AccessToken>, DomainError>;
	/// Not revoked and not expired, of `scope`.
	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AccessToken>, DomainError>;
	async fn save(&mut self, token: &AccessToken) -> Result<(), DomainError>;
}

#[async_trait]
pub trait RefreshFamilyRepository: Send {
	/// Stores the family and its current token hash.
	async fn insert(&mut self, family: &RefreshFamily) -> Result<(), DomainError>;
	async fn find_for_update(
		&mut self,
		id: &FamilyId,
	) -> Result<Option<RefreshFamily>, DomainError>;
	/// The family of a token hash, **current or rotated**.
	async fn find_by_token_for_update(
		&mut self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError>;
	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<RefreshFamily>, DomainError>;
	/// Saves the state; a new current token hash is added and the previous one
	/// stays as rotated.
	async fn save(&mut self, family: &RefreshFamily) -> Result<(), DomainError>;
}

#[async_trait]
pub trait UsedAssertionRepository: Send {
	/// Records the `jti` of the client; `false` if it is already recorded and
	/// has not expired (FR-050).
	async fn record_if_new(
		&mut self,
		assertion: &UsedAssertion,
		now: Timestamp,
	) -> Result<bool, DomainError>;
}

#[async_trait]
pub trait TokenAttemptRepository: Send {
	/// Locks the pair even if it has no record yet, so concurrent failures are
	/// all counted.
	async fn find_for_update(&mut self, key: &AttemptKey) -> Result<TokenAttempts, DomainError>;
	async fn save(&mut self, attempts: &TokenAttempts) -> Result<(), DomainError>;
}

/// Append only (NFR-008).
#[async_trait]
pub trait AuditRepository: Send {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError>;
}
