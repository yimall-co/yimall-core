//! `UnitOfWork` over PostgreSQL. The transaction implements the repositories
//! of `repositories.rs` itself.

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DbBackend, Statement};

use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::session::Session;
use crate::consent_and_grants::application::ports::{Transaction, UnitOfWork};
use crate::consent_and_grants::domain::{
	AuditRepository, ClientId, ConsentRecordRepository, GrantKey, GrantRepository,
	NoticeRepository, Subject,
};
use crate::outbox::{EventId, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::DomainError;

#[derive(Clone)]
pub struct PostgresUnitOfWork {
	pool: PgPool,
}

impl PostgresUnitOfWork {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl UnitOfWork for PostgresUnitOfWork {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		Ok(Box::new(PostgresTransaction {
			session: Session::begin(&self.pool).await?,
			schema: self.pool.schema().to_owned(),
		}))
	}
}

/// Dropping it without `commit` discards the transaction.
pub(super) struct PostgresTransaction {
	pub(super) session: Session,
	/// Keeps apart the locks of two schemas of one database.
	schema: String,
}

impl PostgresTransaction {
	/// Released when the transaction ends.
	async fn advisory_lock(&self, kind: &str, id: &str, shared: bool) -> Result<(), DomainError> {
		// Hand-written SQL (ADR-005): SeaORM does not express advisory locks.
		let sql = if shared {
			"SELECT pg_advisory_xact_lock_shared(hashtextextended($1::text, 0))"
		} else {
			"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))"
		};
		let statement = Statement::from_sql_and_values(
			DbBackend::Postgres,
			sql,
			[format!("{}:{kind}:{id}", self.schema).into()],
		);
		self.session
			.track(self.session.txn().execute_raw(statement).await)
			.map(|_| ())
	}
}

#[async_trait]
impl OutboxWriter for PostgresTransaction {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError> {
		PgOutboxWriter::new(&self.session).enqueue(message).await
	}
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn grants(&mut self) -> &mut dyn GrantRepository {
		self
	}
	fn records(&mut self) -> &mut dyn ConsentRecordRepository {
		self
	}
	fn notices(&mut self) -> &mut dyn NoticeRepository {
		self
	}
	fn audit(&mut self) -> &mut dyn AuditRepository {
		self
	}
	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		self
	}

	/// Always client, user and pair in this order.
	async fn lock_decision(&mut self, key: &GrantKey) -> Result<(), DomainError> {
		let (sub, client) = (key.sub.as_str(), key.client_id.as_str());
		self.advisory_lock("client", client, true).await?;
		self.advisory_lock("sub", sub, true).await?;
		self.advisory_lock("pair", &format!("{sub}:{client}"), false)
			.await
	}

	async fn lock_client(&mut self, client_id: &ClientId) -> Result<(), DomainError> {
		self.advisory_lock("client", client_id.as_str(), false)
			.await
	}

	async fn lock_subject(&mut self, sub: &Subject) -> Result<(), DomainError> {
		self.advisory_lock("sub", sub.as_str(), false).await
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		self.session.commit().await
	}
}
