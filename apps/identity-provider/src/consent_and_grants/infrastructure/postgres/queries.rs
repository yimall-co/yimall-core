//! Reads of the committed state, without transaction or `FOR UPDATE`
//! (ADR-002), and the purge of the expired results.

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

use super::codec::{audit_from_model, grant_from_model, record_from_model, to_datetime};
use super::entity::{audit_event, consent_result, grant};
use super::error::{corrupt, storage_error};
use super::pool::PgPool;
use crate::consent_and_grants::application::ports::{
	AuditFilter, AuditQueries, ConsentRecordQueries, GrantFilter, GrantQueries, HousekeepingStore,
	PAGE_SIZE, Page,
};
use crate::consent_and_grants::domain::{
	AuditEvent, ClientId, ConsentRecord, Grant, GrantKey, RequestHash, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Clone)]
pub struct PostgresQueries {
	pool: PgPool,
}

impl PostgresQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

fn failed(error: DbErr) -> DomainError {
	storage_error(&error)
}

fn offset_of(page: u32) -> u64 {
	u64::try_from(Page::<()>::offset(page)).unwrap_or(u64::MAX)
}

/// One more than a page, to know if there is another.
const FETCHED: u64 = PAGE_SIZE as u64 + 1;

#[async_trait]
impl GrantQueries for PostgresQueries {
	async fn find(&self, key: &GrantKey) -> Result<Option<Grant>, DomainError> {
		let id = (
			key.sub.as_str().to_owned(),
			key.client_id.as_str().to_owned(),
		);
		grant::Entity::find_by_id(id)
			.one(self.pool.db())
			.await
			.map_err(failed)?
			.map(grant_from_model)
			.transpose()
	}

	async fn list(&self, filter: &GrantFilter, page: u32) -> Result<Page<Grant>, DomainError> {
		use grant::Column;
		let mut query = grant::Entity::find();
		if let Some(sub) = &filter.sub {
			query = query.filter(Column::Sub.eq(sub.as_str()));
		}
		if let Some(client_id) = &filter.client_id {
			query = query.filter(Column::ClientId.eq(client_id.as_str()));
		}
		let rows = query
			.order_by_desc(Column::LastExtendedAt)
			.order_by_asc(Column::Sub)
			.order_by_asc(Column::ClientId)
			.offset(offset_of(page))
			.limit(FETCHED)
			.all(self.pool.db())
			.await
			.map_err(failed)?;
		Ok(Page::from_extra(
			rows.into_iter()
				.map(grant_from_model)
				.collect::<Result<_, _>>()?,
		))
	}

	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let found: Vec<String> = grant::Entity::find()
			.filter(grant::Column::Sub.eq(sub.as_str()))
			.select_only()
			.column(grant::Column::ClientId)
			.into_tuple()
			.all(self.pool.db())
			.await
			.map_err(failed)?;
		let mut clients = found
			.iter()
			.map(|id| ClientId::parse(id).map_err(|_| corrupt()))
			.collect::<Result<Vec<_>, _>>()?;
		clients.sort();
		Ok(clients)
	}
}

#[async_trait]
impl ConsentRecordQueries for PostgresQueries {
	async fn find(&self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError> {
		consent_result::Entity::find_by_id(request.as_str())
			.one(self.pool.db())
			.await
			.map_err(failed)?
			.map(|row| record_from_model(request, row))
			.transpose()
	}
}

#[async_trait]
impl AuditQueries for PostgresQueries {
	async fn search(
		&self,
		filter: &AuditFilter,
		page: u32,
	) -> Result<Page<AuditEvent>, DomainError> {
		use audit_event::Column;
		let mut query = audit_event::Entity::find();
		if let Some(kind) = filter.kind {
			query = query.filter(Column::EventType.eq(kind.as_str()));
		}
		if let Some(sub) = &filter.sub {
			query = query.filter(Column::Sub.eq(sub.as_str()));
		}
		if let Some(from) = filter.from {
			query = query.filter(Column::OccurredAt.gte(to_datetime(from)?));
		}
		if let Some(to) = filter.to {
			query = query.filter(Column::OccurredAt.lte(to_datetime(to)?));
		}
		let rows = query
			.order_by_desc(Column::OccurredAt)
			.order_by_desc(Column::Id)
			.offset(offset_of(page))
			.limit(FETCHED)
			.all(self.pool.db())
			.await
			.map_err(failed)?;
		Ok(Page::from_extra(
			rows.into_iter()
				.map(audit_from_model)
				.collect::<Result<_, _>>()?,
		))
	}
}

#[async_trait]
impl HousekeepingStore for PostgresQueries {
	async fn purge_expired(&self, now: Timestamp) -> Result<u64, DomainError> {
		let purged = consent_result::Entity::delete_many()
			.filter(consent_result::Column::ExpiresAt.lte(to_datetime(now)?))
			.exec(self.pool.db())
			.await
			.map_err(failed)?;
		Ok(purged.rows_affected)
	}
}
