//! Transactional scope of the context.

use async_trait::async_trait;

use crate::authorization::domain::{
	AccessTokenRepository, AuditRepository, AuthorizationCodeRepository, ClientId,
	LogoutRequestRepository, PendingRequestRepository, RefreshFamilyRepository, RevocationScope,
	SessionId, Subject, TokenAttemptRepository, UsedAssertionRepository,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// An open transaction. Dropping it without `commit` discards everything.
/// A rejection that revokes (code or refresh reuse) must still commit.
#[async_trait]
pub trait Transaction: Send {
	fn pending_requests(&mut self) -> &mut dyn PendingRequestRepository;
	fn logout_requests(&mut self) -> &mut dyn LogoutRequestRepository;
	fn codes(&mut self) -> &mut dyn AuthorizationCodeRepository;
	fn access_tokens(&mut self) -> &mut dyn AccessTokenRepository;
	fn refresh_families(&mut self) -> &mut dyn RefreshFamilyRepository;
	fn used_assertions(&mut self) -> &mut dyn UsedAssertionRepository;
	fn token_attempts(&mut self) -> &mut dyn TokenAttemptRepository;
	fn audit(&mut self) -> &mut dyn AuditRepository;
	/// Outbox of the context (ADR-004, FR-138): it commits with the fact and
	/// with the local audit, or not at all.
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// Decision D-13: no row exists yet for what is about to be issued, so a
	/// bulk revocation running at the same time could miss it. Issuers hold a
	/// shared advisory lock on the client, the user and the session until the
	/// transaction ends. Take it **before any row lock**, and check what
	/// authorizes the issuance (session, account, client) after it.
	async fn lock_issuance(
		&mut self,
		client: &ClientId,
		sub: Option<&Subject>,
		sid: Option<&SessionId>,
	) -> Result<(), DomainError>;

	/// The exclusive side of [`Self::lock_issuance`]: it waits for the
	/// issuances in flight and holds back the new ones. Every bulk revocation
	/// takes it first, **one scope per transaction**. Code and family scopes
	/// are already serialized by their row locks.
	async fn lock_revocation(&mut self, scope: &RevocationScope) -> Result<(), DomainError>;

	async fn commit(self: Box<Self>) -> Result<(), DomainError>;
}
