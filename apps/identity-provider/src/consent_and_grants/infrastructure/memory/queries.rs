//! Reads and purge of the committed state, with the rules of the PostgreSQL
//! adapter.

use std::cmp::Reverse;

use async_trait::async_trait;

use super::store::InMemoryStore;
use crate::consent_and_grants::application::ports::{
	AuditFilter, AuditQueries, ConsentRecordQueries, GrantFilter, GrantQueries, HousekeepingStore,
	PAGE_SIZE, Page,
};
use crate::consent_and_grants::domain::{
	AuditEvent, ClientId, ConsentRecord, Grant, GrantKey, RequestHash, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

fn page_of<T>(items: impl Iterator<Item = T>, page: u32) -> Page<T> {
	Page::from_extra(
		items
			.skip(Page::<T>::offset(page))
			.take(PAGE_SIZE + 1)
			.collect(),
	)
}

/// An absent filter matches everything.
fn matches<T: PartialEq>(filter: &Option<T>, value: &T) -> bool {
	filter.as_ref().is_none_or(|wanted| wanted == value)
}

#[async_trait]
impl GrantQueries for InMemoryStore {
	async fn find(&self, key: &GrantKey) -> Result<Option<Grant>, DomainError> {
		Ok(self
			.state()?
			.grants
			.iter()
			.find(|grant| grant.key() == key)
			.cloned())
	}

	async fn list(&self, filter: &GrantFilter, page: u32) -> Result<Page<Grant>, DomainError> {
		let mut found: Vec<Grant> = self
			.state()?
			.grants
			.iter()
			.filter(|grant| {
				matches(&filter.sub, &grant.key().sub)
					&& matches(&filter.client_id, &grant.key().client_id)
			})
			.cloned()
			.collect();
		found.sort_by_key(|grant| {
			let key = grant.key();
			(
				Reverse(grant.last_extended_at()),
				key.sub.clone(),
				key.client_id.clone(),
			)
		});
		Ok(page_of(found.into_iter(), page))
	}

	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let mut clients: Vec<ClientId> = self
			.state()?
			.grants
			.iter()
			.filter(|grant| &grant.key().sub == sub)
			.map(|grant| grant.key().client_id.clone())
			.collect();
		clients.sort();
		Ok(clients)
	}
}

#[async_trait]
impl ConsentRecordQueries for InMemoryStore {
	async fn find(&self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError> {
		Ok(self
			.state()?
			.records
			.iter()
			.find(|record| record.request() == request)
			.cloned())
	}
}

#[async_trait]
impl AuditQueries for InMemoryStore {
	async fn search(
		&self,
		filter: &AuditFilter,
		page: u32,
	) -> Result<Page<AuditEvent>, DomainError> {
		let state = self.state()?;
		let mut found: Vec<&AuditEvent> = state
			.audit
			.iter()
			.rev()
			.filter(|event| {
				let data = event.data();
				matches(&filter.kind, &data.kind)
					&& (filter.sub.is_none() || filter.sub == data.sub)
					&& filter
						.from
						.is_none_or(|from| !data.occurred_at.is_before(from))
					&& filter.to.is_none_or(|to| !data.occurred_at.is_after(to))
			})
			.collect();
		// Stable: of two in the same second, the last one saved goes first.
		found.sort_by_key(|event| Reverse(event.occurred_at()));
		Ok(page_of(found.into_iter().cloned(), page))
	}
}

#[async_trait]
impl HousekeepingStore for InMemoryStore {
	async fn purge_expired(&self, now: Timestamp) -> Result<u64, DomainError> {
		// The lock of the transactions: a commit cannot bring back the rows.
		let _gate = self.gate().await;
		let mut state = self.state()?;
		let before = state.records.len();
		state.records.retain(|record| record.is_alive_at(now));
		Ok((before - state.records.len()) as u64)
	}
}
