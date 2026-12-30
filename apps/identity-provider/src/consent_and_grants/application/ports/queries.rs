//! Reads without locks (ADR-002, CQRS-lite).

use async_trait::async_trait;

use crate::consent_and_grants::domain::{
	AuditEvent, AuditKind, ClientId, ConsentRecord, Grant, GrantKey, RequestHash, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Page of every listing of the SPEC.
pub const PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
	pub items: Vec<T>,
	pub has_more: bool,
}

impl<T> Page<T> {
	/// From up to `PAGE_SIZE + 1` items: the extra one only tells that there
	/// are more.
	pub fn from_extra(mut items: Vec<T>) -> Self {
		let has_more = items.len() > PAGE_SIZE;
		items.truncate(PAGE_SIZE);
		Self { items, has_more }
	}

	/// How many items come before `page`, which starts at 1.
	pub fn offset(page: u32) -> usize {
		(page.max(1) as usize - 1).saturating_mul(PAGE_SIZE)
	}
}

/// Every filter that is present must match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrantFilter {
	pub sub: Option<Subject>,
	pub client_id: Option<ClientId>,
}

#[async_trait]
pub trait GrantQueries: Send + Sync {
	async fn find(&self, key: &GrantKey) -> Result<Option<Grant>, DomainError>;
	/// The most recently extended first.
	async fn list(&self, filter: &GrantFilter, page: u32) -> Result<Page<Grant>, DomainError>;
	/// FR-055: the client of every current grant of a user, sorted.
	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError>;
}

#[async_trait]
pub trait ConsentRecordQueries: Send + Sync {
	/// Also one that already expired.
	async fn find(&self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
	pub kind: Option<AuditKind>,
	pub sub: Option<Subject>,
	/// Included.
	pub from: Option<Timestamp>,
	/// Included.
	pub to: Option<Timestamp>,
}

#[async_trait]
pub trait AuditQueries: Send + Sync {
	/// The newest first.
	async fn search(
		&self,
		filter: &AuditFilter,
		page: u32,
	) -> Result<Page<AuditEvent>, DomainError>;
}

/// Discards the results whose request expired (SPEC, section 12). Grants and
/// audit events are never purged.
#[async_trait]
pub trait HousekeepingStore: Send + Sync {
	/// How many were removed.
	async fn purge_expired(&self, now: Timestamp) -> Result<u64, DomainError>;
}
