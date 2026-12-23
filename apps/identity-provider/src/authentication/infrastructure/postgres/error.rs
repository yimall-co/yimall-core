//! Errors of the PostgreSQL adapter. Deliberate copy of the other contexts':
//! each one owns its infrastructure (ADR-002).

use sea_orm::{DbErr, RuntimeErr, sqlx};
use thiserror::Error;

use crate::shared_kernel::DomainError;

/// SQLSTATE (five characters) of a database error, if it has one.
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

/// Name of the violated constraint (unique index, `CHECK`...), if any.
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

/// Runtime storage failure. Only the SQLSTATE code (five characters, no
/// values) is kept: the PostgreSQL error text may quote keys and data
/// (NFR-007). A failure to get a pooled connection (exhausted or down) is
/// told apart.
pub(super) fn storage_error(error: &DbErr) -> DomainError {
	if matches!(error, DbErr::ConnectionAcquire(_)) {
		return DomainError::unavailable("no database connection available");
	}
	match sqlstate_of(error) {
		Some(state) => DomainError::unavailable(format!("storage failure (SQLSTATE {state})")),
		None => DomainError::unavailable("storage failure"),
	}
}

/// A stored row that cannot be interpreted.
pub(super) fn corrupt() -> DomainError {
	DomainError::unavailable("a stored record does not have a valid format")
}

/// Safe description of a startup failure: never the database error text nor
/// the URL (they may carry the password).
pub(super) fn init_detail(error: &DbErr) -> String {
	match sqlstate_of(error) {
		Some(state) => format!("database failure (SQLSTATE {state})"),
		None => "the database did not answer or refused the connection".to_owned(),
	}
}

/// Failure to prepare the storage at startup (connection or migrations).
/// It never includes the URL or the password.
#[derive(Debug, Error)]
pub enum StorageInitError {
	/// The connection URL could not be interpreted.
	#[error("the database URL is not a valid connection URL")]
	InvalidUrl,
	/// The schema name is not a simple PostgreSQL identifier.
	#[error("the schema name is not a valid identifier")]
	InvalidSchema,
	/// The connection to the database could not be opened.
	#[error("could not connect to the database: {0}")]
	Connect(String),
	/// The migrations failed.
	#[error("the database migrations failed: {0}")]
	Migration(String),
}
