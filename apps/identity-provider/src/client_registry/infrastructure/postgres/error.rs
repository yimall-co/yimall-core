//! Errores del adaptador PostgreSQL.

use thiserror::Error;

use super::migrations::MigrationError;
use crate::shared_kernel::DomainError;

/// Fallo de almacenamiento en tiempo de ejecución. Solo se conserva el
/// código SQLSTATE (cinco caracteres, sin valores): el texto del error de
/// PostgreSQL puede citar claves y datos (NFR-003).
pub(super) fn storage_error(error: &postgres::Error) -> DomainError {
	match error.code() {
		Some(state) => DomainError::unavailable(format!(
			"fallo de almacenamiento (SQLSTATE {})",
			state.code()
		)),
		None => DomainError::unavailable("fallo de almacenamiento"),
	}
}

/// Un dato guardado no se puede interpretar (formato inesperado o estado
/// incoherente): el almacenamiento no es fiable para esa fila.
pub(super) fn corrupt_data() -> DomainError {
	DomainError::unavailable("dato persistido con un formato inesperado")
}

/// La conexión del pool no está disponible (agotada o caída).
pub(super) fn pool_unavailable() -> DomainError {
	DomainError::unavailable("no hay conexión disponible con la base de datos")
}

/// Fallo al preparar el almacenamiento al arrancar (pool o migraciones).
/// Nunca incluye la URL ni la contraseña.
#[derive(Debug, Error)]
pub enum StorageInitError {
	/// La URL de conexión no se pudo interpretar.
	#[error("IDP_DATABASE_URL no es una URL de conexión válida")]
	InvalidUrl,
	/// No se pudo abrir la conexión con la base de datos.
	#[error("no se pudo conectar con la base de datos: {0}")]
	Connect(String),
	/// Las migraciones fallaron.
	#[error("las migraciones de la base de datos fallaron: {0}")]
	Migration(#[from] MigrationError),
}
