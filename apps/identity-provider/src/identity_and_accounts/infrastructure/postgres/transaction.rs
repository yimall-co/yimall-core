//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL (SeaORM).

use std::sync::Arc;

use async_trait::async_trait;

use super::audit::PgAudit;
use super::factor_repositories::{PgBackupCodes, PgSecondFactors};
use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::repositories::{PgAccounts, PgAttempts, PgEmailChanges, PgSends, PgVerifications};
use super::session::Session;
use crate::identity_and_accounts::application::ports::{Transaction, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountAuditRepository, AccountRepository, BackupCodeRepository, EmailChangeRepository,
	RegistrationAttemptRepository, SecondFactorRepository, VerificationRepository,
	VerificationSendRepository,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// Abre transacciones sobre un pool de conexiones PostgreSQL. Las
/// transacciones no se serializan entre sí: la consistencia sale de los
/// candados consultivos por correo y por IP (`pg_advisory_xact_lock`) y de los
/// índices únicos de las tablas (ADR-002).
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
			accounts: PgAccounts::new(Arc::clone(&session)),
			email_changes: PgEmailChanges::new(Arc::clone(&session)),
			verifications: PgVerifications::new(Arc::clone(&session)),
			sends: PgSends::new(Arc::clone(&session)),
			attempts: PgAttempts::new(Arc::clone(&session)),
			factors: PgSecondFactors::new(Arc::clone(&session)),
			backup_codes: PgBackupCodes::new(Arc::clone(&session)),
			audit: PgAudit::new(Arc::clone(&session)),
			outbox: PgOutboxWriter::new(Arc::clone(&session)),
			session,
		}))
	}
}

/// Transacción abierta. Soltarla sin `commit` descarta la transacción
/// (cuando se suelta el último `Arc` de la sesión) y devuelve la conexión al
/// pool.
struct PostgresTransaction {
	accounts: PgAccounts,
	email_changes: PgEmailChanges,
	verifications: PgVerifications,
	sends: PgSends,
	attempts: PgAttempts,
	factors: PgSecondFactors,
	backup_codes: PgBackupCodes,
	audit: PgAudit,
	outbox: PgOutboxWriter,
	session: Arc<Session>,
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn accounts(&mut self) -> &mut dyn AccountRepository {
		&mut self.accounts
	}

	fn email_changes(&mut self) -> &mut dyn EmailChangeRepository {
		&mut self.email_changes
	}

	fn verifications(&mut self) -> &mut dyn VerificationRepository {
		&mut self.verifications
	}

	fn verification_sends(&mut self) -> &mut dyn VerificationSendRepository {
		&mut self.sends
	}

	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptRepository {
		&mut self.attempts
	}

	fn second_factors(&mut self) -> &mut dyn SecondFactorRepository {
		&mut self.factors
	}

	fn backup_codes(&mut self) -> &mut dyn BackupCodeRepository {
		&mut self.backup_codes
	}

	fn audit(&mut self) -> &mut dyn AccountAuditRepository {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			accounts,
			email_changes,
			verifications,
			sends,
			attempts,
			factors,
			backup_codes,
			audit,
			outbox,
			session,
		} = *self;
		// Los repositorios comparten la sesión por `Arc`: se sueltan antes de
		// confirmar para quedarse con la única referencia.
		drop((
			accounts,
			email_changes,
			verifications,
			sends,
			attempts,
			factors,
			backup_codes,
			audit,
			outbox,
		));
		match Arc::try_unwrap(session) {
			Ok(session) => session.commit().await,
			Err(_) => Err(DomainError::unavailable(
				"la sesión sigue compartida: no se confirmó nada",
			)),
		}
	}
}
