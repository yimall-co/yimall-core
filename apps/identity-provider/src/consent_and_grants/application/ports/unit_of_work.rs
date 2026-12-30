//! Transactional scope of the context.

use async_trait::async_trait;

use crate::consent_and_grants::domain::{
	AuditRepository, ClientId, ConsentRecordRepository, GrantKey, GrantRepository,
	NoticeRepository, Subject,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// An open transaction. Dropping it without `commit` discards everything.
#[async_trait]
pub trait Transaction: Send {
	fn grants(&mut self) -> &mut dyn GrantRepository;
	fn records(&mut self) -> &mut dyn ConsentRecordRepository;
	fn notices(&mut self) -> &mut dyn NoticeRepository;
	fn audit(&mut self) -> &mut dyn AuditRepository;
	/// It commits with the fact and with the local audit, or not at all
	/// (ADR-004).
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// One decision at a time per pair, and none while a notice about its
	/// client or its user is being applied. The first grant of a pair has no
	/// row to lock yet, so a bulk removal could miss it. Take it before any
	/// other operation, and check the client after it.
	async fn lock_decision(&mut self, key: &GrantKey) -> Result<(), DomainError>;

	/// Waits for the decisions in flight about a client and holds back the new
	/// ones.
	async fn lock_client(&mut self, client_id: &ClientId) -> Result<(), DomainError>;

	/// The same for a user.
	async fn lock_subject(&mut self, sub: &Subject) -> Result<(), DomainError>;

	async fn commit(self: Box<Self>) -> Result<(), DomainError>;
}
