//! Write repositories over the staged state of a transaction. Events are not
//! storage: the stored copies carry none.

use std::collections::BTreeSet;

use async_trait::async_trait;

use super::store::MemoryTransaction;
use crate::consent_and_grants::domain::{
	AuditEvent, AuditRepository, ClientId, ConsentRecord, ConsentRecordRepository, Grant, GrantKey,
	GrantRepository, NoticeId, NoticeRepository, RequestHash, Scope, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

fn stored(grant: &Grant) -> Grant {
	let mut copy = grant.clone();
	copy.pull_events();
	copy
}

impl MemoryTransaction {
	fn first(&self, limit: usize, matches: impl Fn(&Grant) -> bool) -> Vec<Grant> {
		self.staged
			.grants
			.iter()
			.filter(|grant| matches(grant))
			.take(limit)
			.cloned()
			.collect()
	}
}

#[async_trait]
impl GrantRepository for MemoryTransaction {
	async fn find_for_update(&mut self, key: &GrantKey) -> Result<Option<Grant>, DomainError> {
		Ok(self.first(1, |grant| grant.key() == key).pop())
	}

	async fn insert(&mut self, grant: &Grant) -> Result<(), DomainError> {
		if self.staged.grants.iter().any(|g| g.key() == grant.key()) {
			return Err(DomainError::conflict("the grant already exists"));
		}
		self.staged.grants.push(stored(grant));
		Ok(())
	}

	async fn save(&mut self, grant: &Grant) -> Result<(), DomainError> {
		let slot = self
			.staged
			.grants
			.iter_mut()
			.find(|g| g.key() == grant.key())
			.ok_or_else(|| DomainError::not_found("the grant does not exist"))?;
		*slot = stored(grant);
		Ok(())
	}

	async fn delete(&mut self, key: &GrantKey) -> Result<(), DomainError> {
		self.staged.grants.retain(|grant| grant.key() != key);
		Ok(())
	}

	async fn of_client_for_update(
		&mut self,
		client_id: &ClientId,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		Ok(self.first(limit, |grant| &grant.key().client_id == client_id))
	}

	async fn exceeding_for_update(
		&mut self,
		client_id: &ClientId,
		registered: &BTreeSet<Scope>,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		Ok(self.first(limit, |grant| {
			&grant.key().client_id == client_id
				&& !grant.permissions().scopes().is_subset(registered)
		}))
	}

	async fn of_subject_for_update(
		&mut self,
		sub: &Subject,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		Ok(self.first(limit, |grant| &grant.key().sub == sub))
	}
}

#[async_trait]
impl ConsentRecordRepository for MemoryTransaction {
	async fn find(&mut self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError> {
		Ok(self
			.staged
			.records
			.iter()
			.find(|record| record.request() == request)
			.cloned())
	}

	async fn insert(&mut self, record: &ConsentRecord) -> Result<(), DomainError> {
		if self
			.staged
			.records
			.iter()
			.any(|r| r.request() == record.request())
		{
			return Err(DomainError::conflict("the request already has a result"));
		}
		self.staged.records.push(record.clone());
		Ok(())
	}
}

#[async_trait]
impl NoticeRepository for MemoryTransaction {
	async fn is_applied(&mut self, notice: &NoticeId) -> Result<bool, DomainError> {
		Ok(self.staged.notices.contains(notice))
	}

	async fn mark_applied(&mut self, notice: &NoticeId, _: Timestamp) -> Result<(), DomainError> {
		if !self.staged.notices.contains(notice) {
			self.staged.notices.push(notice.clone());
		}
		Ok(())
	}
}

#[async_trait]
impl AuditRepository for MemoryTransaction {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		self.staged.audit.push(event.clone());
		Ok(())
	}
}
