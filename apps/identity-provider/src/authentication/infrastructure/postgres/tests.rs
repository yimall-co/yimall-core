//! Tests of the PostgreSQL adapter that do **not** need a database: the known
//! migrations and connection errors. The tests against a real database are in
//! `tests/authn_storage_contract.rs` and are skipped without
//! `TEST_DATABASE_URL`.

use std::time::Duration;

use super::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_from_url, connect_pool_in_schema,
	migration_count,
};

// Base, sessions, lockout, second-factor state, recovery, outbox and audit.
#[test]
fn the_context_ships_the_base_session_and_lockout_migrations() {
	assert_eq!(migration_count(), 9);
}

// ADR-002: schema `<app>_<context>`
#[test]
fn the_schema_follows_the_adr002_convention() {
	assert_eq!(SCHEMA, "idp_authentication");
}

#[tokio::test]
async fn an_invalid_url_is_rejected_without_echoing_it() {
	let error = connect_pool_from_url("this is not a url ::: s3cr3t", PoolSettings::default())
		.await
		.err()
		.expect("invalid URL");
	assert!(matches!(error, StorageInitError::InvalidUrl));
	assert!(!error.to_string().contains("s3cr3t"));
}

// The schema is interpolated into startup SQL: only simple identifiers.
#[tokio::test]
async fn a_schema_name_that_is_not_a_simple_identifier_is_rejected() {
	for bad in [
		"",
		"public",
		"Public",
		"1schema",
		"a-b",
		"a\"; DROP SCHEMA x; --",
		"with space",
		&"a".repeat(64),
	] {
		let error = connect_pool_in_schema(
			"postgres://idp:s3cr3t@127.0.0.1:1/idp",
			bad,
			PoolSettings::default(),
		)
		.await
		.err()
		.expect("invalid schema");
		assert!(matches!(error, StorageInitError::InvalidSchema), "{bad:?}");
	}
}

// NFR-007: a connection failure does not leak the password
#[tokio::test]
async fn a_connection_failure_does_not_leak_the_password() {
	// loopback port 1 refuses the connection
	let settings = PoolSettings {
		max_size: 1,
		connection_timeout: Duration::from_millis(300),
	};
	let error = connect_pool_from_url("postgres://idp:s3cr3t-pw@127.0.0.1:1/idp", settings)
		.await
		.err()
		.expect("no server");
	assert!(matches!(error, StorageInitError::Connect(_)));
	assert!(!error.to_string().contains("s3cr3t-pw"));
	assert!(!format!("{error:?}").contains("s3cr3t-pw"));
}
