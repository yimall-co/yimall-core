//! Transactional session: one pooled connection with an open transaction.
//! Dropping it without commit discards the transaction.

use std::sync::atomic::{AtomicBool, Ordering};

use sea_orm::{DatabaseTransaction, DbErr, IsolationLevel, TransactionTrait};

use super::error::storage_error;
use super::pool::PgPool;
use crate::shared_kernel::DomainError;

pub(super) struct Session {
	txn: DatabaseTransaction,
	/// A statement failed. PostgreSQL then leaves the transaction aborted and
	/// a `COMMIT` would discard it **without error**, so it must not be tried.
	failed: AtomicBool,
}

impl Session {
	pub(super) async fn begin(pool: &PgPool) -> Result<Self, DomainError> {
		// The row locks rely on READ COMMITTED: a statement that follows a
		// lock sees what the transaction waited for committed.
		let txn = pool
			.db()
			.begin_with_config(Some(IsolationLevel::ReadCommitted), None)
			.await
			.map_err(|e| storage_error(&e))?;
		Ok(Self {
			txn,
			failed: AtomicBool::new(false),
		})
	}

	pub(super) fn txn(&self) -> &DatabaseTransaction {
		&self.txn
	}

	/// Translates the result of a statement; an error marks the session as
	/// failed.
	pub(super) fn track<T>(&self, result: Result<T, DbErr>) -> Result<T, DomainError> {
		result.map_err(|error| {
			self.failed.store(true, Ordering::SeqCst);
			storage_error(&error)
		})
	}

	/// Discards the transaction at once and releases its locks.
	pub(super) async fn rollback(self) -> Result<(), DomainError> {
		self.txn.rollback().await.map_err(|e| storage_error(&e))
	}

	/// Commits. If a statement failed before, or `COMMIT` fails, nothing is
	/// saved and the result is `Unavailable`.
	pub(super) async fn commit(self) -> Result<(), DomainError> {
		if self.failed.load(Ordering::SeqCst) {
			let _ = self.txn.rollback().await;
			return Err(DomainError::unavailable(
				"the transaction aborted by a previous error: nothing was saved",
			));
		}
		self.txn.commit().await.map_err(|e| storage_error(&e))
	}
}
