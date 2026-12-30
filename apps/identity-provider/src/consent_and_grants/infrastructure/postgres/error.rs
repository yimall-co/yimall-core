//! Errors of the PostgreSQL adapter. Deliberate copy of the one of the other
//! contexts: each one owns its infrastructure (ADR-002).

use sea_orm::{DbErr, RuntimeErr, sqlx};
use thiserror::Error;

use crate::shared_kernel::DomainError;

/// SQLSTATE of a database error, if it has one.
fn sqlstate_of(error: &DbErr) -> Option<String> {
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

/// A stored row that cannot be translated to domain types.
pub(super) fn corrupt() -> DomainError {
	DomainError::unavailable("a stored record does not have a valid format")
}

/// Runtime storage failure. Only the SQLSTATE is kept: the text of a
/// PostgreSQL error can quote keys and data (NFR-010).
pub(super) fn storage_error(error: &DbErr) -> DomainError {
	if matches!(error, DbErr::ConnectionAcquire(_)) {
		return DomainError::unavailable("no database connection is available");
	}
	match sqlstate_of(error) {
		Some(state) => DomainError::unavailable(format!("storage failure (SQLSTATE {state})")),
		None => DomainError::unavailable("storage failure"),
	}
}

/// Safe description of a start-up failure: never the text of the database
/// error or of the URL, which can carry the password.
pub(super) fn init_detail(error: &DbErr) -> String {
	match sqlstate_of(error) {
		Some(state) => format!("database failure (SQLSTATE {state})"),
		None => "the database did not answer or refused the connection".to_owned(),
	}
}

/// Failure while preparing the storage at start-up. Never includes the URL or
/// the password.
#[derive(Debug, Error)]
pub enum StorageInitError {
	#[error("IDP_DATABASE_URL is not a valid connection URL")]
	InvalidUrl,
	#[error("the schema name is not a valid identifier")]
	InvalidSchema,
	#[error("could not connect to the database: {0}")]
	Connect(String),
	#[error("the database migrations failed: {0}")]
	Migration(String),
}
