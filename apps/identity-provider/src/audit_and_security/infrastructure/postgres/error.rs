//! Errores del adaptador PostgreSQL.

use sea_orm::{DbErr, RuntimeErr, sqlx};
use thiserror::Error;

use crate::shared_kernel::DomainError;

/// SQLSTATE (cinco caracteres) de un error de la base, si lo tiene.
pub(super) fn sqlstate_of(error: &DbErr) -> Option<String> {
	let (DbErr::Conn(runtime) | DbErr::Exec(runtime) | DbErr::Query(runtime)) = error else {
		return None;
	};
	match runtime {
		RuntimeErr::SqlxError(inner) => match inner.as_ref() {
			sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
			_ => None,
		},
		_ => None,
	}
}

/// Fallo de almacenamiento en tiempo de ejecución. Solo se conserva el
/// código SQLSTATE (cinco caracteres, sin valores): el texto del error de
/// PostgreSQL puede citar claves y datos (NFR-003). Un fallo al obtener una
/// conexión del pool (agotado o caído) se distingue aparte.
pub(super) fn storage_error(error: &DbErr) -> DomainError {
	if matches!(error, DbErr::ConnectionAcquire(_)) {
		return pool_unavailable();
	}
	match sqlstate_of(error) {
		Some(state) => {
			DomainError::unavailable(format!("fallo de almacenamiento (SQLSTATE {state})"))
		}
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

/// Descripción segura de un fallo de arranque: nunca el texto del error de
/// la base ni de la URL (pueden llevar la contraseña).
pub(super) fn init_detail(error: &DbErr) -> String {
	match sqlstate_of(error) {
		Some(state) => format!("fallo de la base de datos (SQLSTATE {state})"),
		None => "la base de datos no respondió o rechazó la conexión".to_owned(),
	}
}

/// Fallo al preparar el almacenamiento al arrancar (conexión o migraciones).
/// Nunca incluye la URL ni la contraseña.
#[derive(Debug, Error)]
pub enum StorageInitError {
	/// La URL de conexión o el nombre del esquema no se pudieron interpretar.
	#[error("IDP_DATABASE_URL no es una URL de conexión válida")]
	InvalidUrl,
	/// El nombre de esquema no es un identificador simple de PostgreSQL.
	#[error("el nombre del esquema no es un identificador válido")]
	InvalidSchema,
	/// No se pudo abrir la conexión con la base de datos.
	#[error("no se pudo conectar con la base de datos: {0}")]
	Connect(String),
	/// Las migraciones fallaron.
	#[error("las migraciones de la base de datos fallaron: {0}")]
	Migration(String),
}
