//! Write repositories (CQRS-lite). What a `*_for_update` returns stays locked
//! until the transaction ends; reads without mutation use the query ports of
//! the application (ADR-002).

use std::collections::BTreeSet;

use async_trait::async_trait;

use super::{
	AuditEvent, ClientId, ConsentRecord, Grant, GrantKey, NoticeId, RequestHash, Scope, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[async_trait]
pub trait GrantRepository: Send {
	async fn find_for_update(&mut self, key: &GrantKey) -> Result<Option<Grant>, DomainError>;
	async fn insert(&mut self, grant: &Grant) -> Result<(), DomainError>;
	async fn save(&mut self, grant: &Grant) -> Result<(), DomainError>;
	async fn delete(&mut self, key: &GrantKey) -> Result<(), DomainError>;

	/// Up to `limit` grants of a client.
	async fn of_client_for_update(
		&mut self,
		client_id: &ClientId,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError>;

	/// Up to `limit` grants of a client with a scope that is not in
	/// `registered`.
	async fn exceeding_for_update(
		&mut self,
		client_id: &ClientId,
		registered: &BTreeSet<Scope>,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError>;

	/// Up to `limit` grants of a user.
	async fn of_subject_for_update(
		&mut self,
		sub: &Subject,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError>;
}

#[async_trait]
pub trait ConsentRecordRepository: Send {
	async fn find(&mut self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError>;
	async fn insert(&mut self, record: &ConsentRecord) -> Result<(), DomainError>;
}

/// The notices already applied (FR-043).
#[async_trait]
pub trait NoticeRepository: Send {
	async fn is_applied(&mut self, notice: &NoticeId) -> Result<bool, DomainError>;
	/// Marking it twice is not an error.
	async fn mark_applied(&mut self, notice: &NoticeId, at: Timestamp) -> Result<(), DomainError>;
}

/// Append-only (NFR-009).
#[async_trait]
pub trait AuditRepository: Send {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError>;
}
