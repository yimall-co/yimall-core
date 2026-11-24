//! Sesión transaccional: una conexión del pool con una transacción abierta.
//!
//! Los repositorios de la transacción comparten la sesión por `Arc`. Se
//! usan `BEGIN`/`COMMIT`/`ROLLBACK` explícitos sobre la conexión propia de
//! la sesión en vez de `postgres::Transaction`, que toma prestado el
//! cliente y obligaría a una estructura autorreferenciada.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::error::{pool_unavailable, storage_error};
use super::pool::{PgConnection, PgPool};
use crate::shared_kernel::DomainError;

pub(super) struct Session {
	conn: Mutex<PgConnection>,
	/// La transacción sigue abierta (ni confirmada ni descartada).
	open: AtomicBool,
	/// Una sentencia falló. PostgreSQL deja entonces la transacción
	/// abortada y un `COMMIT` la descartaría **sin error**: por eso un
	/// fallo previo impide confirmar.
	failed: AtomicBool,
}

impl Session {
	/// Toma una conexión del pool y abre la transacción.
	pub(super) fn begin(pool: &PgPool) -> Result<Self, DomainError> {
		let mut conn = pool.get().map_err(|_| pool_unavailable())?;
		conn.batch_execute("BEGIN").map_err(|e| storage_error(&e))?;
		Ok(Self {
			conn: Mutex::new(conn),
			open: AtomicBool::new(true),
			failed: AtomicBool::new(false),
		})
	}

	/// Ejecuta `work` con la conexión. Un error de la base marca la sesión
	/// como fallida y se traduce a `DomainError::Unavailable`.
	pub(super) fn run<T>(
		&self,
		work: impl FnOnce(&mut postgres::Client) -> Result<T, postgres::Error>,
	) -> Result<T, DomainError> {
		let mut conn = self
			.conn
			.lock()
			.map_err(|_| DomainError::unavailable("la conexión quedó inutilizable"))?;
		work(&mut conn).map_err(|error| {
			self.failed.store(true, Ordering::SeqCst);
			storage_error(&error)
		})
	}

	/// Confirma la transacción. Si una sentencia anterior falló, o si
	/// `COMMIT` falla, no se guarda nada y el resultado es `Unavailable`.
	pub(super) fn commit(&self) -> Result<(), DomainError> {
		if self.failed.load(Ordering::SeqCst) {
			self.rollback();
			return Err(DomainError::unavailable(
				"la transacción abortó por un error previo: no se guardó nada",
			));
		}
		let outcome = self
			.conn
			.lock()
			.map_err(|_| DomainError::unavailable("la conexión quedó inutilizable"))
			.and_then(|mut conn| conn.batch_execute("COMMIT").map_err(|e| storage_error(&e)));
		match outcome {
			Ok(()) => {
				self.open.store(false, Ordering::SeqCst);
				Ok(())
			}
			Err(error) => {
				self.rollback();
				Err(error)
			}
		}
	}

	/// Descarta la transacción si sigue abierta. Los errores se ignoran: si
	/// la conexión está rota, `r2d2` la descarta al devolverla al pool.
	fn rollback(&self) {
		if self.open.swap(false, Ordering::SeqCst)
			&& let Ok(mut conn) = self.conn.lock()
		{
			let _ = conn.batch_execute("ROLLBACK");
		}
	}
}

impl Drop for Session {
	/// Soltar la transacción sin confirmar es el *rollback* (D-1).
	fn drop(&mut self) {
		self.rollback();
	}
}
