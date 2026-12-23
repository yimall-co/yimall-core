//! Local audit trail over PostgreSQL: the writer inside the transaction of the
//! fact and the read side.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select};

use super::codec::{audit_from_model, audit_to_active, to_datetime};
use super::entity::audit_event;
use super::error::storage_error;
use super::pool::PgPool;
use super::session::Session;
use crate::authentication::application::ports::{
	AUDIT_PAGE_SIZE, AuditEventFilter, AuditEventPage, AuditQueries,
};
use crate::authentication::domain::{AuditRepository, AuthnAuditEvent};
use crate::shared_kernel::DomainError;

pub(super) struct PgAudit {
	session: Arc<Session>,
}

impl PgAudit {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl AuditRepository for PgAudit {
	async fn append(&mut self, event: &AuthnAuditEvent) -> Result<(), DomainError> {
		self.session.track(
			audit_event::Entity::insert(audit_to_active(event)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

/// The given filters, combined with `AND`.
fn filtered(filter: &AuditEventFilter) -> Result<Select<audit_event::Entity>, DomainError> {
	use audit_event::Column;
	let mut query = audit_event::Entity::find();
	if let Some(kind) = filter.kind {
		query = query.filter(Column::EventType.eq(kind.as_str()));
	}
	if let Some(subject) = &filter.subject {
		query = query.filter(Column::Subject.eq(subject.as_str()));
	}
	if let Some(from) = filter.from {
		query = query.filter(Column::OccurredAt.gte(to_datetime(from)?));
	}
	if let Some(to) = filter.to {
		query = query.filter(Column::OccurredAt.lte(to_datetime(to)?));
	}
	Ok(query)
}

/// Reads of the audit trail over the committed state.
#[derive(Clone)]
pub struct PostgresAuditQueries {
	pool: PgPool,
}

impl PostgresAuditQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl AuditQueries for PostgresAuditQueries {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let limit = AUDIT_PAGE_SIZE as u64;
		let rows = filtered(filter)?
			.order_by_desc(audit_event::Column::OccurredAt)
			.order_by_desc(audit_event::Column::Id)
			.limit(limit + 1)
			.offset(u64::from(page.max(1) - 1) * limit)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let has_more = rows.len() > AUDIT_PAGE_SIZE;
		let events = rows
			.into_iter()
			.take(AUDIT_PAGE_SIZE)
			.map(audit_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		Ok(AuditEventPage { events, has_more })
	}
}
