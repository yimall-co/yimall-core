//! `UnitOfWork` and transactional repositories over PostgreSQL (SeaORM).

use std::sync::Arc;

use async_trait::async_trait;

use super::audit::PgAudit;
use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::repositories::{
	PgEmailCodes, PgKnownBrowsers, PgLoginAttempts, PgPendingLogins, PgRecoveries, PgSessions,
};
use super::session::Session;
use crate::authentication::application::ports::{Transaction, UnitOfWork};
use crate::authentication::domain::{
	AuditRepository, EmailCodeRepository, KnownBrowserRepository, LoginAttemptRepository,
	PendingLoginRepository, RecoveryRepository, SessionRepository,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// Opens transactions on a PostgreSQL connection pool. Transactions are not
/// serialized between themselves: consistency comes from the per-browser
/// advisory lock (`pg_advisory_xact_lock`) and the unique indexes (ADR-002).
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
		let session = Arc::new(Session::begin(&self.pool).await?);
		Ok(Box::new(PostgresTransaction {
			sessions: PgSessions::new(Arc::clone(&session)),
			known_browsers: PgKnownBrowsers::new(Arc::clone(&session)),
			login_attempts: PgLoginAttempts::new(Arc::clone(&session)),
			pending_logins: PgPendingLogins::new(Arc::clone(&session)),
			recoveries: PgRecoveries::new(Arc::clone(&session)),
			email_codes: PgEmailCodes::new(Arc::clone(&session)),
			audit: PgAudit::new(Arc::clone(&session)),
			outbox: PgOutboxWriter::new(Arc::clone(&session)),
			session,
		}))
	}
}

/// Open transaction. Dropping it without `commit` discards the transaction
/// (when the last `Arc` of the session is dropped) and returns the connection
/// to the pool.
struct PostgresTransaction {
	sessions: PgSessions,
	known_browsers: PgKnownBrowsers,
	login_attempts: PgLoginAttempts,
	pending_logins: PgPendingLogins,
	recoveries: PgRecoveries,
	email_codes: PgEmailCodes,
	audit: PgAudit,
	outbox: PgOutboxWriter,
	session: Arc<Session>,
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn sessions(&mut self) -> &mut dyn SessionRepository {
		&mut self.sessions
	}

	fn known_browsers(&mut self) -> &mut dyn KnownBrowserRepository {
		&mut self.known_browsers
	}

	fn login_attempts(&mut self) -> &mut dyn LoginAttemptRepository {
		&mut self.login_attempts
	}

	fn pending_logins(&mut self) -> &mut dyn PendingLoginRepository {
		&mut self.pending_logins
	}

	fn recoveries(&mut self) -> &mut dyn RecoveryRepository {
		&mut self.recoveries
	}

	fn email_codes(&mut self) -> &mut dyn EmailCodeRepository {
		&mut self.email_codes
	}

	fn audit(&mut self) -> &mut dyn AuditRepository {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			sessions,
			known_browsers,
			login_attempts,
			pending_logins,
			recoveries,
			email_codes,
			audit,
			outbox,
			session,
		} = *self;
		// The repositories share the session through `Arc`: they are dropped
		// before committing to keep the only reference.
		drop((
			sessions,
			known_browsers,
			login_attempts,
			pending_logins,
			recoveries,
			email_codes,
			audit,
			outbox,
		));
		match Arc::try_unwrap(session) {
			Ok(session) => session.commit().await,
			Err(_) => Err(DomainError::unavailable(
				"the session is still shared: nothing was committed",
			)),
		}
	}
}
