//! Auditoría local de cuentas sobre PostgreSQL: el escritor dentro de la
//! transacción del hecho, la consulta de lectura y la limpieza periódica.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select};

use super::codec::{audit_from_model, audit_to_active, to_datetime};
use super::entity::{
	account, audit_event, email_change, registration_attempt, registration_verification,
	verification_send,
};
use super::error::{corrupt, storage_error};
use super::queries::PostgresAccountQueries;
use super::session::Session;
use crate::identity_and_accounts::application::ports::{
	AUDIT_PAGE_SIZE, AccountAuditQueries, AuditEventFilter, AuditEventPage, HousekeepingStore,
	PurgeReport,
};
use crate::identity_and_accounts::domain::{AccountAuditEvent, AccountAuditRepository, AccountId};
use crate::shared_kernel::{DomainError, Timestamp};

pub(super) struct PgAudit {
	session: Arc<Session>,
}

impl PgAudit {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl AccountAuditRepository for PgAudit {
	async fn append(&mut self, event: &AccountAuditEvent) -> Result<(), DomainError> {
		self.session.track(
			audit_event::Entity::insert(audit_to_active(event)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

/// Los filtros enviados, combinados con `AND`.
fn filtered(filter: &AuditEventFilter) -> Result<Select<audit_event::Entity>, DomainError> {
	use audit_event::Column;
	let mut query = audit_event::Entity::find();
	if let Some(kind) = filter.kind {
		query = query.filter(Column::EventType.eq(kind.as_str()));
	}
	if let Some(subject) = &filter.subject {
		query = query.filter(Column::Subject.eq(subject.as_str()));
	}
	if let Some(ip) = filter.ip {
		query = query.filter(Column::Ip.eq(ip.to_string()));
	}
	if let Some(from) = filter.from {
		query = query.filter(Column::OccurredAt.gte(to_datetime(from)?));
	}
	if let Some(to) = filter.to {
		query = query.filter(Column::OccurredAt.lte(to_datetime(to)?));
	}
	Ok(query)
}

#[async_trait]
impl AccountAuditQueries for PostgresAccountQueries {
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
			.all(self.pool().db())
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

#[async_trait]
impl HousekeepingStore for PostgresAccountQueries {
	async fn purge(
		&self,
		attempts_before: Timestamp,
		sends_before: Timestamp,
		verifications_before: Timestamp,
	) -> Result<PurgeReport, DomainError> {
		let db = self.pool().db();
		let attempts = registration_attempt::Entity::delete_many()
			.filter(registration_attempt::Column::AttemptedAt.lt(to_datetime(attempts_before)?))
			.exec(db)
			.await
			.map_err(|error| storage_error(&error))?;
		let sends = verification_send::Entity::delete_many()
			.filter(verification_send::Column::SentAt.lt(to_datetime(sends_before)?))
			.exec(db)
			.await
			.map_err(|error| storage_error(&error))?;
		let verifications = registration_verification::Entity::delete_many()
			.filter(
				registration_verification::Column::IssuedAt.lt(to_datetime(verifications_before)?),
			)
			.exec(db)
			.await
			.map_err(|error| storage_error(&error))?;
		let email_changes = email_change::Entity::delete_many()
			.filter(email_change::Column::IssuedAt.lt(to_datetime(verifications_before)?))
			.exec(db)
			.await
			.map_err(|error| storage_error(&error))?;
		Ok(PurgeReport {
			registration_attempts: attempts.rows_affected,
			verification_sends: sends.rows_affected,
			verifications: verifications.rows_affected,
			email_changes: email_changes.rows_affected,
		})
	}

	async fn due_deletions(
		&self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<AccountId>, DomainError> {
		account::Entity::find()
			.select_only()
			.column(account::Column::Sub)
			.filter(account::Column::DeletionDueAt.lte(to_datetime(now)?))
			.order_by_asc(account::Column::DeletionDueAt)
			.limit(limit as u64)
			.into_tuple::<String>()
			.all(self.pool().db())
			.await
			.map_err(|error| storage_error(&error))?
			.iter()
			.map(|sub| AccountId::restore(sub).map_err(|_| corrupt()))
			.collect()
	}
}
