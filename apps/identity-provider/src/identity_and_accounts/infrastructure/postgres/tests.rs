//! Pruebas del adaptador PostgreSQL que **no** necesitan una base de datos:
//! las migraciones conocidas y los errores de conexión. Las pruebas contra una
//! base real están en `tests/identity_storage_contract.rs` y se omiten sin
//! `TEST_DATABASE_URL`.

use std::time::Duration;

use super::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_from_url, connect_pool_in_schema,
	migration_count,
};

// Base (esquema propio) + cuentas y verificaciones + contadores de T-02 + rol
// de administrador de T-03 + segundos factores y códigos de respaldo de T-04
// + salida/auditoría de T-05 + tipo de auditoría `password_reset`.
#[test]
fn the_context_ships_the_base_and_registration_migrations() {
	assert_eq!(migration_count(), 10);
}

// ADR-002: esquema `<app>_<contexto>`
#[test]
fn the_schema_follows_the_adr002_convention() {
	assert_eq!(SCHEMA, "idp_identity_and_accounts");
}

#[tokio::test]
async fn an_invalid_url_is_rejected_without_echoing_it() {
	let error = connect_pool_from_url("esto no es una url ::: s3cr3t", PoolSettings::default())
		.await
		.err()
		.expect("URL inválida");
	assert!(matches!(error, StorageInitError::InvalidUrl));
	assert!(!error.to_string().contains("s3cr3t"));
}

// El esquema se interpola en SQL de arranque: solo identificadores simples.
#[tokio::test]
async fn a_schema_name_that_is_not_a_simple_identifier_is_rejected() {
	for bad in [
		"",
		"public",
		"Public",
		"1schema",
		"a-b",
		"a\"; DROP SCHEMA x; --",
		"con espacio",
		&"a".repeat(64),
	] {
		let error = connect_pool_in_schema(
			"postgres://idp:s3cr3t@127.0.0.1:1/idp",
			bad,
			PoolSettings::default(),
		)
		.await
		.err()
		.expect("esquema inválido");
		assert!(matches!(error, StorageInitError::InvalidSchema), "{bad:?}");
	}
}

// NFR-001: un fallo de conexión no filtra la contraseña
#[tokio::test]
async fn a_connection_failure_does_not_leak_the_password() {
	// el puerto 1 de loopback rechaza la conexión
	let settings = PoolSettings {
		max_size: 1,
		connection_timeout: Duration::from_millis(300),
	};
	let error = connect_pool_from_url("postgres://idp:s3cr3t-pw@127.0.0.1:1/idp", settings)
		.await
		.err()
		.expect("sin servidor");
	assert!(matches!(error, StorageInitError::Connect(_)));
	assert!(!error.to_string().contains("s3cr3t-pw"));
	assert!(!format!("{error:?}").contains("s3cr3t-pw"));
}
