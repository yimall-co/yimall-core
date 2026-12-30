//! Write repositories over the open transaction.

use std::collections::BTreeSet;

use async_trait::async_trait;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select};

use super::codec::{
	audit_to_active, grant_from_model, grant_to_active, record_from_model, record_to_active,
	scopes_to_json, to_datetime,
};
use super::entity::{applied_notice, audit_event, consent_result, grant};
use super::transaction::PostgresTransaction;
use crate::consent_and_grants::domain::{
	AuditEvent, AuditRepository, ClientId, ConsentRecord, ConsentRecordRepository, Grant, GrantKey,
	GrantRepository, NoticeId, NoticeRepository, RequestHash, Scope, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

impl PostgresTransaction {
	/// Up to `limit` grants, locked in the order of their key.
	async fn locked_grants(
		&self,
		query: Select<grant::Entity>,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		let rows = self.session.track(
			query
				.order_by_asc(grant::Column::Sub)
				.order_by_asc(grant::Column::ClientId)
				.limit(u64::try_from(limit).unwrap_or(u64::MAX))
				.lock_exclusive()
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(grant_from_model).collect()
	}
}

fn by_key(key: &GrantKey) -> (String, String) {
	(
		key.sub.as_str().to_owned(),
		key.client_id.as_str().to_owned(),
	)
}

fn of_client(client_id: &ClientId) -> Select<grant::Entity> {
	grant::Entity::find().filter(grant::Column::ClientId.eq(client_id.as_str()))
}

#[async_trait]
impl GrantRepository for PostgresTransaction {
	async fn find_for_update(&mut self, key: &GrantKey) -> Result<Option<Grant>, DomainError> {
		self.locked_grants(grant::Entity::find_by_id(by_key(key)), 1)
			.await
			.map(|mut found| found.pop())
	}

	async fn insert(&mut self, grant: &Grant) -> Result<(), DomainError> {
		self.session.track(
			grant::Entity::insert(grant_to_active(grant)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn save(&mut self, grant: &Grant) -> Result<(), DomainError> {
		self.session.track(
			grant::Entity::update(grant_to_active(grant)?)
				.exec(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn delete(&mut self, key: &GrantKey) -> Result<(), DomainError> {
		self.session.track(
			grant::Entity::delete_by_id(by_key(key))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn of_client_for_update(
		&mut self,
		client_id: &ClientId,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		self.locked_grants(of_client(client_id), limit).await
	}

	async fn exceeding_for_update(
		&mut self,
		client_id: &ClientId,
		registered: &BTreeSet<Scope>,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		// Hand-written condition (ADR-005): SeaORM does not express the `<@`
		// (is contained by) operator of `jsonb`.
		let exceeding = Expr::cust_with_values(
			r#"NOT ("grants"."scopes" <@ $1::jsonb)"#,
			[scopes_to_json(registered)],
		);
		self.locked_grants(of_client(client_id).filter(exceeding), limit)
			.await
	}

	async fn of_subject_for_update(
		&mut self,
		sub: &Subject,
		limit: usize,
	) -> Result<Vec<Grant>, DomainError> {
		let query = grant::Entity::find().filter(grant::Column::Sub.eq(sub.as_str()));
		self.locked_grants(query, limit).await
	}
}

#[async_trait]
impl ConsentRecordRepository for PostgresTransaction {
	/// No row lock: the decisions of a request are serialized by the lock of
	/// its pair.
	async fn find(&mut self, request: &RequestHash) -> Result<Option<ConsentRecord>, DomainError> {
		self.session
			.track(
				consent_result::Entity::find_by_id(request.as_str())
					.one(self.session.txn())
					.await,
			)?
			.map(|row| record_from_model(request, row))
			.transpose()
	}

	async fn insert(&mut self, record: &ConsentRecord) -> Result<(), DomainError> {
		self.session.track(
			consent_result::Entity::insert(record_to_active(record)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

#[async_trait]
impl NoticeRepository for PostgresTransaction {
	async fn is_applied(&mut self, notice: &NoticeId) -> Result<bool, DomainError> {
		let key = (notice.source().as_str().to_owned(), notice.id().to_owned());
		let found = self.session.track(
			applied_notice::Entity::find_by_id(key)
				.one(self.session.txn())
				.await,
		)?;
		Ok(found.is_some())
	}

	async fn mark_applied(&mut self, notice: &NoticeId, at: Timestamp) -> Result<(), DomainError> {
		let row = applied_notice::ActiveModel {
			source: Set(notice.source().as_str().to_owned()),
			notice_id: Set(notice.id().to_owned()),
			applied_at: Set(to_datetime(at)?),
		};
		self.session.track(
			applied_notice::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

#[async_trait]
impl AuditRepository for PostgresTransaction {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		self.session.track(
			audit_event::Entity::insert(audit_to_active(event)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}
