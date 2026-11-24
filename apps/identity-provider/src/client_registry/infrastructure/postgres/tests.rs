//! Pruebas del adaptador PostgreSQL que **no** necesitan una base de datos:
//! el ejecutor de migraciones contra un doble, el esquema JSON de los
//! metadatos, las migraciones como texto y los errores de conexión. Las
//! pruebas contra una base real están en `tests/storage_contract.rs` y
//! se omiten sin `TEST_DATABASE_URL`.

use std::time::Duration;

use super::codec::{metadata_from_json, metadata_to_json};
use super::migrations::{
	AppliedMigration, MIGRATIONS, Migration, MigrationBackend, MigrationError, run_migrations,
};
use super::{PoolSettings, StorageInitError, connect_pool_from_url};
use crate::client_registry::domain::client::test_support::{
	Env, native_public_draft, secret_client, valid_draft,
};
use crate::client_registry::domain::{AlgorithmPolicy, ClientMetadataDraft, RegistrationOrigin};
use crate::shared_kernel::DomainError;

// ---- Ejecutor de migraciones contra un doble ------------------------------

#[derive(Default)]
struct FakeBackend {
	history: Vec<AppliedMigration>,
	calls: Vec<String>,
	fail_on_version: Option<i64>,
}

impl MigrationBackend for FakeBackend {
	fn lock(&mut self) -> Result<(), MigrationError> {
		self.calls.push("lock".to_owned());
		Ok(())
	}

	fn unlock(&mut self) -> Result<(), MigrationError> {
		self.calls.push("unlock".to_owned());
		Ok(())
	}

	fn ensure_history_table(&mut self) -> Result<(), MigrationError> {
		self.calls.push("ensure".to_owned());
		Ok(())
	}

	fn applied(&mut self) -> Result<Vec<AppliedMigration>, MigrationError> {
		Ok(self.history.clone())
	}

	fn apply(&mut self, migration: &Migration) -> Result<(), MigrationError> {
		if self.fail_on_version == Some(migration.version) {
			return Err(MigrationError::Database {
				step: "aplicar una migración",
				sqlstate: "42601".to_owned(),
			});
		}
		self.calls.push(format!("apply {}", migration.version));
		self.history.push(AppliedMigration {
			version: migration.version,
			checksum: migration.checksum(),
		});
		Ok(())
	}
}

fn applied(migration: &Migration) -> AppliedMigration {
	AppliedMigration {
		version: migration.version,
		checksum: migration.checksum(),
	}
}

#[test]
fn a_fresh_database_gets_every_migration_in_order() {
	let mut backend = FakeBackend::default();
	let report = run_migrations(&mut backend, MIGRATIONS).unwrap();
	assert_eq!(report.applied, vec![1, 2, 3]);
	assert_eq!(report.already_applied, 0);
	assert_eq!(
		backend.calls,
		["lock", "ensure", "apply 1", "apply 2", "apply 3", "unlock"]
	);
}

// el ejecutor es idempotente: repetirlo no aplica nada
#[test]
fn running_twice_applies_nothing_the_second_time() {
	let mut backend = FakeBackend::default();
	run_migrations(&mut backend, MIGRATIONS).unwrap();
	backend.calls.clear();
	let report = run_migrations(&mut backend, MIGRATIONS).unwrap();
	assert!(report.applied.is_empty());
	assert_eq!(report.already_applied, MIGRATIONS.len());
	assert!(backend.calls.iter().all(|call| !call.starts_with("apply")));
}

#[test]
fn only_the_pending_migrations_are_applied() {
	let mut backend = FakeBackend {
		history: vec![applied(&MIGRATIONS[0])],
		..FakeBackend::default()
	};
	let report = run_migrations(&mut backend, MIGRATIONS).unwrap();
	assert_eq!(report.applied, vec![2, 3]);
	assert_eq!(report.already_applied, 1);
}

#[test]
fn an_edited_migration_is_refused() {
	let mut backend = FakeBackend {
		history: vec![AppliedMigration {
			version: 1,
			checksum: "otra-suma".to_owned(),
		}],
		..FakeBackend::default()
	};
	assert_eq!(
		run_migrations(&mut backend, MIGRATIONS),
		Err(MigrationError::ChecksumMismatch { version: 1 })
	);
	assert!(
		backend.calls.iter().all(|call| !call.starts_with("apply")),
		"no se aplica nada"
	);
}

#[test]
fn a_database_ahead_of_the_code_is_refused() {
	let mut backend = FakeBackend {
		history: vec![
			applied(&MIGRATIONS[0]),
			AppliedMigration {
				version: 99,
				checksum: "x".to_owned(),
			},
		],
		..FakeBackend::default()
	};
	assert_eq!(
		run_migrations(&mut backend, MIGRATIONS),
		Err(MigrationError::UnknownApplied { version: 99 })
	);
}

#[test]
fn a_gap_in_the_applied_versions_is_refused() {
	let mut backend = FakeBackend {
		history: vec![applied(&MIGRATIONS[0]), applied(&MIGRATIONS[2])],
		..FakeBackend::default()
	};
	assert_eq!(
		run_migrations(&mut backend, MIGRATIONS),
		Err(MigrationError::OutOfOrder { missing: 2 })
	);
}

// una migración que falla detiene la ejecución, no anota las siguientes y
// suelta el candado
#[test]
fn a_failing_migration_stops_the_run_and_releases_the_lock() {
	let mut backend = FakeBackend {
		fail_on_version: Some(2),
		..FakeBackend::default()
	};
	let error = run_migrations(&mut backend, MIGRATIONS).unwrap_err();
	assert!(matches!(error, MigrationError::Database { .. }));
	assert_eq!(backend.history.len(), 1, "solo la primera quedó anotada");
	assert_eq!(backend.calls.last().map(String::as_str), Some("unlock"));
	// una nueva ejecución retoma desde la fallida
	backend.fail_on_version = None;
	let report = run_migrations(&mut backend, MIGRATIONS).unwrap();
	assert_eq!(report.applied, vec![2, 3]);
}

#[test]
fn invalid_definitions_are_refused_before_touching_the_database() {
	let gap = [
		Migration {
			version: 1,
			name: "a",
			sql: "SELECT 1",
		},
		Migration {
			version: 3,
			name: "c",
			sql: "SELECT 1",
		},
	];
	let empty = [Migration {
		version: 1,
		name: "a",
		sql: "  \n",
	}];
	for definition in [&gap[..], &empty[..]] {
		let mut backend = FakeBackend::default();
		assert!(matches!(
			run_migrations(&mut backend, definition),
			Err(MigrationError::InvalidDefinition(_))
		));
		assert!(backend.calls.is_empty());
	}
}

// ---- Las migraciones como texto -------------------------------------------

#[test]
fn the_shipped_migrations_are_well_formed() {
	for (index, migration) in MIGRATIONS.iter().enumerate() {
		assert_eq!(migration.version, i64::try_from(index + 1).unwrap());
		assert!(!migration.name.is_empty());
		assert!(!migration.sql.trim().is_empty());
		assert_eq!(migration.checksum().len(), 64, "SHA-256 hexadecimal");
		assert_eq!(
			migration.sql.matches('(').count(),
			migration.sql.matches(')').count(),
			"paréntesis balanceados en la migración {}",
			migration.version
		);
	}
	let mut sums: Vec<String> = MIGRATIONS.iter().map(Migration::checksum).collect();
	sums.sort();
	sums.dedup();
	assert_eq!(sums.len(), MIGRATIONS.len());
}

/// Nombres de columna declarados con tabulador en las migraciones.
fn declared_columns() -> Vec<String> {
	MIGRATIONS
		.iter()
		.flat_map(|migration| migration.sql.lines())
		.filter(|line| line.starts_with('\t') && !line.starts_with("\t\t"))
		.filter_map(|line| line.split_whitespace().next())
		.map(|word| word.trim_end_matches(',').to_owned())
		.filter(|word| word.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
		.collect()
}

// NFR-002 / NFR-009: el esquema no tiene columnas con secretos en claro
#[test]
fn nfr002_nfr009_no_column_holds_a_plaintext_secret() {
	let columns = declared_columns();
	for expected in ["secret_hash", "registration_token_hash", "token_hash"] {
		assert!(columns.iter().any(|c| c == expected), "{expected}");
	}
	let forbidden = [
		"client_secret",
		"secret",
		"token",
		"registration_access_token",
		"initial_access_token",
		"access_token",
		"password",
	];
	for column in &columns {
		assert!(!forbidden.contains(&column.as_str()), "{column}");
	}
}

// NFR-005: la tabla de auditoría rechaza UPDATE, DELETE y TRUNCATE
#[test]
fn nfr005_the_audit_migration_installs_the_append_only_triggers() {
	let sql = MIGRATIONS[1].sql;
	assert!(sql.contains("BEFORE UPDATE OR DELETE ON audit_events"));
	assert!(sql.contains("BEFORE TRUNCATE ON audit_events"));
	assert!(sql.contains("RAISE EXCEPTION"));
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

#[test]
fn an_invalid_url_is_rejected_without_echoing_it() {
	let error = connect_pool_from_url("esto no es una url ::: s3cr3t", PoolSettings::default())
		.expect_err("URL inválida");
	assert!(matches!(error, StorageInitError::InvalidUrl));
	assert!(!error.to_string().contains("s3cr3t"));
}

// NFR-003: un fallo de conexión no filtra la contraseña
#[test]
fn nfr003_a_connection_failure_does_not_leak_the_password() {
	// el puerto 1 de loopback rechaza la conexión
	let settings = PoolSettings {
		max_size: 1,
		connection_timeout: Duration::from_millis(300),
	};
	let error = connect_pool_from_url("postgres://idp:s3cr3t-pw@127.0.0.1:1/idp", settings)
		.expect_err("sin servidor");
	assert!(matches!(error, StorageInitError::Connect(_)));
	assert!(!error.to_string().contains("s3cr3t-pw"));
	assert!(!format!("{error:?}").contains("s3cr3t-pw"));
}
