//! Pruebas del adaptador PostgreSQL que **no** necesitan una base de datos:
//! el esquema JSON de los metadatos, los migradores conocidos y los errores
//! de conexión. Las pruebas contra una base real están en
//! `tests/storage_contract.rs` y se omiten sin `TEST_DATABASE_URL`.

use std::time::Duration;

use super::codec::{metadata_from_json, metadata_to_json};
use super::{
	PoolSettings, StorageInitError, connect_pool_from_url, connect_pool_in_schema, migration_count,
};
use crate::client_registry::domain::client::test_support::{
	Env, native_public_draft, secret_client, valid_draft,
};
use crate::client_registry::domain::{AlgorithmPolicy, ClientMetadataDraft, RegistrationOrigin};
use crate::shared_kernel::DomainError;

// El código conoce las tres migraciones del contexto (antes 0001-0003 SQL).
#[test]
fn the_context_ships_three_migrations() {
	assert_eq!(migration_count(), 3);
}

// ---- Esquema JSON de los metadatos ----------------------------------------

fn assert_json_round_trip(draft: ClientMetadataDraft, env: &Env) {
	let metadata = env.validate(draft, RegistrationOrigin::Token).unwrap();
	let primitives = metadata.to_primitives();
	let json = metadata_to_json(&primitives);
	assert_eq!(metadata_from_json(&json).unwrap(), primitives);
}

#[test]
fn metadata_survives_the_json_column() {
	assert_json_round_trip(valid_draft(), &Env::mvp());
	assert_json_round_trip(native_public_draft(), &Env::mvp());
	let draft = ClientMetadataDraft {
		client_name: Some("Panel de flota".to_owned()),
		contacts: Some(vec!["ops@ejemplo.co".to_owned()]),
		id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
		id_token_encrypted_response_enc: Some("A256GCM".to_owned()),
		jwks: Some(crate::client_registry::domain::client::test_support::rsa_jwks()),
		userinfo_signed_response_alg: Some("none".to_owned()),
		..valid_draft()
	};
	let env = Env::mvp()
		.with_policy(AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A256GCM"]));
	assert_json_round_trip(draft, &env);
}

#[test]
fn the_json_column_exposes_the_client_name_for_the_listing() {
	let primitives = secret_client().metadata().to_primitives();
	let json = metadata_to_json(&primitives);
	assert_eq!(json["client_name"], serde_json::Value::Null);
	let named = ClientMetadataDraft {
		client_name: Some("Panel".to_owned()),
		..valid_draft()
	};
	let metadata = Env::mvp()
		.validate(named, RegistrationOrigin::Open)
		.unwrap();
	assert_eq!(
		metadata_to_json(&metadata.to_primitives())["client_name"],
		"Panel"
	);
}

#[test]
fn a_malformed_json_column_is_reported_as_unavailable() {
	for broken in [
		serde_json::json!(["no", "es", "un", "objeto"]),
		serde_json::json!({"redirect_uris": "no-es-una-lista"}),
		serde_json::json!({"application_type": 7}),
	] {
		assert!(matches!(
			metadata_from_json(&broken),
			Err(DomainError::Unavailable { .. })
		));
	}
}

// ---- Errores de conexión ---------------------------------------------------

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

// NFR-003: un fallo de conexión no filtra la contraseña
#[tokio::test]
async fn nfr003_a_connection_failure_does_not_leak_the_password() {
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
