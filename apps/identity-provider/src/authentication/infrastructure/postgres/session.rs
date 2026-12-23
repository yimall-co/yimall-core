//! Transactional session: a pooled connection with an open transaction.
//!
//! The repositories of a transaction share the session through an `Arc`.
//! Dropping it without committing discards the transaction.

use std::sync::atomic::{AtomicBool, Ordering};

use sea_orm::{DatabaseTransaction, DbErr, TransactionTrait};

use super::error::storage_error;
use super::pool::PgPool;
use crate::shared_kernel::DomainError;

pub(super) struct Session {
	txn: DatabaseTransaction,
	/// A statement failed. PostgreSQL then leaves the transaction aborted and
	/// a `COMMIT` would discard it **without error**: that is why a previous
	/// failure prevents committing.
	failed: AtomicBool,
}

impl Session {
	/// Takes a pooled connection and opens the transaction (`BEGIN`).
	pub(super) async fn begin(pool: &PgPool) -> Result<Self, DomainError> {
		let txn = pool.db().begin().await.map_err(|e| storage_error(&e))?;
		Ok(Self {
			txn,
			failed: AtomicBool::new(false),
		})
	}

	/// The transaction to run statements on.
	pub(super) fn txn(&self) -> &DatabaseTransaction {
		&self.txn
	}

	/// Translates the result of a statement. A database error marks the
	/// session as failed and becomes `DomainError::Unavailable`.
	pub(super) fn track<T>(&self, result: Result<T, DbErr>) -> Result<T, DomainError> {
		result.map_err(|error| {
			self.mark_failed();
			storage_error(&error)
		})
	}

	/// Marks the session as failed (a statement failed and the error was
	/// translated elsewhere).
	pub(super) fn mark_failed(&self) {
		self.failed.store(true, Ordering::SeqCst);
	}

	/// Rolls the transaction back at once (it releases the locks it holds).
	pub(super) async fn rollback(self) -> Result<(), DomainError> {
		self.txn.rollback().await.map_err(|e| storage_error(&e))
	}

	/// Commits the transaction. If a previous statement failed, or if `COMMIT`
	/// fails, nothing is saved and the result is `Unavailable`.
	pub(super) async fn commit(self) -> Result<(), DomainError> {
		if self.failed.load(Ordering::SeqCst) {
			let _ = self.txn.rollback().await;
			return Err(DomainError::unavailable(
				"the transaction aborted because of a previous error: nothing was saved",
			));
		}
		self.txn.commit().await.map_err(|e| storage_error(&e))
	}
}
