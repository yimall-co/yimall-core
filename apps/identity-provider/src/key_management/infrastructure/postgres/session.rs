//! Sesión transaccional: una conexión del pool con una transacción abierta.
//!
//! Los repositorios de la transacción comparten la sesión por `Arc`. Soltar
//! la sesión sin confirmar descarta la transacción (D-1).

use std::sync::atomic::{AtomicBool, Ordering};

use sea_orm::{DatabaseTransaction, DbErr, TransactionTrait};

use super::error::storage_error;
use super::pool::PgPool;
use crate::shared_kernel::DomainError;

pub(super) struct Session {
	txn: DatabaseTransaction,
	/// Una sentencia falló. PostgreSQL deja entonces la transacción
	/// abortada y un `COMMIT` la descartaría **sin error**: por eso un
	/// fallo previo impide confirmar.
	failed: AtomicBool,
}

impl Session {
	/// Toma una conexión del pool y abre la transacción (`BEGIN`).
	pub(super) async fn begin(pool: &PgPool) -> Result<Self, DomainError> {
		let txn = pool.db().begin().await.map_err(|e| storage_error(&e))?;
		Ok(Self {
			txn,
			failed: AtomicBool::new(false),
		})
	}

	/// La transacción sobre la que ejecutar sentencias.
	pub(super) fn txn(&self) -> &DatabaseTransaction {
		&self.txn
	}

	/// Marca la sesión como fallida sin pasar por `track` (el llamante ya
	/// tradujo el error).
	pub(super) fn mark_failed(&self) {
		self.failed.store(true, Ordering::SeqCst);
	}

	/// Traduce el resultado de una sentencia. Un error de la base marca la
	/// sesión como fallida y se convierte en `DomainError::Unavailable`.
	pub(super) fn track<T>(&self, result: Result<T, DbErr>) -> Result<T, DomainError> {
		result.map_err(|error| {
			self.failed.store(true, Ordering::SeqCst);
			storage_error(&error)
		})
	}

	/// Descarta la transacción y libera sus bloqueos de inmediato.
	pub(super) async fn rollback(self) -> Result<(), DomainError> {
		self.txn.rollback().await.map_err(|e| storage_error(&e))
	}

	/// Confirma la transacción. Si una sentencia anterior falló, o si
	/// `COMMIT` falla, no se guarda nada y el resultado es `Unavailable`.
	pub(super) async fn commit(self) -> Result<(), DomainError> {
		if self.failed.load(Ordering::SeqCst) {
			let _ = self.txn.rollback().await;
			return Err(DomainError::unavailable(
				"la transacción abortó por un error previo: no se guardó nada",
			));
		}
		self.txn.commit().await.map_err(|e| storage_error(&e))
	}
}
