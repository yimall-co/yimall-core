//! `UnitOfWork` over PostgreSQL. The transaction implements the repositories
//! of `repositories.rs` itself.

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DbBackend, Statement};

use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::session::Session;
use crate::authorization::application::ports::{Transaction, UnitOfWork};
use crate::authorization::domain::{
	AccessTokenRepository, AuditRepository, AuthorizationCodeRepository, ClientId,
	LogoutRequestRepository, PendingRequestRepository, RefreshFamilyRepository, RevocationScope,
	SessionId, Subject, TokenAttemptRepository, UsedAssertionRepository,
};
use crate::outbox::{EventId, NewOutboxMessage, OutboxWriter};
use crate::shared_kernel::DomainError;

/// Transactions are not serialized among themselves: consistency comes from
/// the row locks and the unique keys.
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
	/// Part of the advisory locks: they are one space for the whole database.
	schema: String,
}

impl PostgresTransaction {
	/// Transaction-scoped advisory lock (decision D-13).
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
	fn pending_requests(&mut self) -> &mut dyn PendingRequestRepository {
		self
	}
	fn logout_requests(&mut self) -> &mut dyn LogoutRequestRepository {
		self
	}
	fn codes(&mut self) -> &mut dyn AuthorizationCodeRepository {
		self
	}
	fn access_tokens(&mut self) -> &mut dyn AccessTokenRepository {
		self
	}
	fn refresh_families(&mut self) -> &mut dyn RefreshFamilyRepository {
		self
	}
	fn used_assertions(&mut self) -> &mut dyn UsedAssertionRepository {
		self
	}
	fn token_attempts(&mut self) -> &mut dyn TokenAttemptRepository {
		self
	}
	fn audit(&mut self) -> &mut dyn AuditRepository {
		self
	}
	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		self
	}

	/// Always client, user and session in this order.
	async fn lock_issuance(
		&mut self,
		client: &ClientId,
		sub: Option<&Subject>,
		sid: Option<&SessionId>,
	) -> Result<(), DomainError> {
		self.advisory_lock("client", client.as_str(), true).await?;
		if let Some(sub) = sub {
			self.advisory_lock("sub", sub.as_str(), true).await?;
		}
		if let Some(sid) = sid {
			self.advisory_lock("sid", sid.as_str(), true).await?;
		}
		Ok(())
	}

	async fn lock_revocation(&mut self, scope: &RevocationScope) -> Result<(), DomainError> {
		let (kind, id) = match scope {
			RevocationScope::Client(client) | RevocationScope::ClientUpTo(client, _) => {
				("client", client.as_str())
			}
			RevocationScope::User(sub) | RevocationScope::Grant { sub, .. } => {
				("sub", sub.as_str())
			}
			RevocationScope::Session(sid) => ("sid", sid.as_str()),
			RevocationScope::Code(_) | RevocationScope::Family(_) => return Ok(()),
		};
		self.advisory_lock(kind, id, false).await
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		self.session.commit().await
	}
}
