//! Errores del adaptador PostgreSQL. Copia deliberada de la de los demás
//! contextos: cada uno es dueño de su infraestructura (ADR-002).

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

/// Nombre de la restricción violada (índice único, `CHECK`…), si la hay.
pub(super) fn constraint_of(error: &DbErr) -> Option<String> {
	let (DbErr::Conn(runtime) | DbErr::Exec(runtime) | DbErr::Query(runtime)) = error else {
		return None;
	};
	match runtime {
		RuntimeErr::SqlxError(inner) => match inner.as_ref() {
			sqlx::Error::Database(db) => db.constraint().map(str::to_owned),
			_ => None,
		},
		_ => None,
	}
}

/// Una fila guardada que no se puede traducir a tipos del dominio.
pub(super) fn corrupt() -> DomainError {
	DomainError::unavailable("un registro guardado no tiene un formato válido")
}

/// Fallo de almacenamiento en tiempo de ejecución. Solo se conserva el
/// código SQLSTATE (cinco caracteres, sin valores): el texto del error de
/// PostgreSQL puede citar claves y datos (NFR-008). Un fallo al obtener una
/// conexión del pool (agotado o caído) se distingue aparte.
pub(super) fn storage_error(error: &DbErr) -> DomainError {
	if matches!(error, DbErr::ConnectionAcquire(_)) {
		return DomainError::unavailable("no hay conexión disponible con la base de datos");
	}
	match sqlstate_of(error) {
		Some(state) => {
			DomainError::unavailable(format!("fallo de almacenamiento (SQLSTATE {state})"))
		}
		None => DomainError::unavailable("fallo de almacenamiento"),
	}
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
	/// La URL de conexión no se pudo interpretar.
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
