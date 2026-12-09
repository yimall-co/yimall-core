//! Pruebas que solo tienen sentido contra PostgreSQL real: el esquema
//! `idp_key_management` y sus migraciones, índices únicos, restricciones,
//! el trigger de auditoría y la custodia del material. Se omiten sin
//! `TEST_DATABASE_URL`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use identity_provider::key_management::application::ports::{
	GeneratedKeyPair, KeyGenerationError, KeyGenerator, PrivateKeyCipher,
};
use identity_provider::key_management::application::{
	BootstrapKeys, BootstrapOutcome, Custody, DegradedReason, KeyInventory,
};
use identity_provider::key_management::domain::{Actor, Algorithm, AuditEvent, Kid, PrivateKeyDer};
use identity_provider::key_management::infrastructure::crypto::{
	AesGcmPrivateKeyCipher, MasterKey, RustCryptoKeyGenerator, SystemClock,
};
use identity_provider::key_management::infrastructure::postgres::{
	PoolSettings, PostgresKeyQueries, PostgresUnitOfWork, SCHEMA, StorageInitError,
	connect_pool_in_schema, migrate, migration_count,
};

use super::backends::{PgBackend, sqlstate, test_database_url};
use super::support::{active, jwk, ts};

const TABLES: [&str; 6] = [
	"keys",
	"audit_events",
	"outbox",
	"outbox_confirmations",
	"outbox_failed_events",
	"seaql_migrations",
];

macro_rules! pg_tests {
	($($name:ident => |$backend:ident| $body:block),+ $(,)?) => {
		$(
			#[tokio::test(flavor = "multi_thread")]
			async fn $name() {
				let Some($backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
					return;
				};
				$body
			}
		)+
	};
}

fn tables_in(schema: &str) -> String {
	format!("SELECT count(*) FROM pg_tables WHERE schemaname = '{schema}'")
}

/// INSERT crudo de una fila de `keys` con material cifrado ficticio.
fn raw_key(kid_char: char, alg: &str, key_use: &str, status: &str, extra: &str) -> String {
	let kid = kid_char.to_string().repeat(43);
	let (kty, crv) = match alg {
		"ES256" => ("EC", "'P-256'"),
		"EdDSA" => ("OKP", "'Ed25519'"),
		_ => ("RSA", "NULL"),
	};
	format!(
		"INSERT INTO keys (kid, alg, key_use, kty, crv, public_jwk, status, generated_at, \
		 published_at, activated_at, private_format_version, private_nonce, private_ciphertext) \
		 VALUES ('{kid}', '{alg}', '{key_use}', '{kty}', {crv}, '{{\"kty\":\"{kty}\"}}'::jsonb, \
		 '{status}', now(), now(), now(), 1, decode('000000000000000000000000','hex'), \
		 decode(repeat('ab', 40),'hex')) {extra}"
	)
}

// ---- Esquema aislado y migraciones (ADR-002, ADR-003) ----------------------

pg_tests! {
	everything_lives_in_the_context_schema_and_nothing_in_public => |backend| {
		assert_eq!(backend.count(&tables_in(&backend.schema)).await, 6);
		for table in TABLES {
			let in_schema = backend
				.count(&format!(
					"SELECT count(*) FROM pg_tables WHERE schemaname = '{}' AND tablename = '{table}'",
					backend.schema
				))
				.await;
			assert_eq!(in_schema, 1, "{table}");
			let in_public = backend
				.count(&format!(
					"SELECT count(*) FROM pg_tables WHERE schemaname = 'public' AND tablename = '{table}'"
				))
				.await;
			assert_eq!(in_public, 0, "{table} no debe existir en public");
		}
	},
	migrations_are_recorded_in_the_own_history_table_and_are_idempotent => |backend| {
		let sql = "SELECT count(*) FROM seaql_migrations";
		assert_eq!(backend.count(sql).await, i64::try_from(migration_count()).unwrap());
		assert_eq!(migration_count(), 3);
		migrate(&backend.pool).await.unwrap();
		assert_eq!(backend.count(sql).await, 3);
	},
	the_context_schema_name_is_the_adr002_convention => |backend| {
		assert_eq!(SCHEMA, "idp_key_management");
		assert_eq!(backend.pool.schema(), backend.schema);
		let error = connect_pool_in_schema(&backend.url, "public", PoolSettings::default())
			.await
			.err()
			.expect("public se rechaza");
		assert!(matches!(error, StorageInitError::InvalidSchema));
	},
}

// ---- Índices únicos parciales (NFR-007) -------------------------------------

pg_tests! {
	partial_unique_indexes_allow_one_active_and_one_next_per_algorithm => |backend| {
		backend.exec(&raw_key('A', "ES256", "sig", "active", "")).await.unwrap();
		// otra activa del mismo algoritmo: violación de unicidad
		let error = backend
			.exec(&raw_key('B', "ES256", "sig", "active", ""))
			.await
			.expect_err("segunda activa");
		assert_eq!(sqlstate(&error), "23505");
		// otro algoritmo sí
		backend.exec(&raw_key('C', "EdDSA", "sig", "active", "")).await.unwrap();
		// una siguiente por algoritmo
		backend.exec(&raw_key('D', "ES256", "sig", "next", "")).await.unwrap();
		let error = backend
			.exec(&raw_key('E', "ES256", "sig", "next", ""))
			.await
			.expect_err("segunda siguiente");
		assert_eq!(sqlstate(&error), "23505");
		// el kid también es único
		let error = backend
			.exec(&raw_key('A', "RS256", "sig", "active", ""))
			.await
			.expect_err("kid repetido");
		assert_eq!(sqlstate(&error), "23505");
	},
}

// ---- Restricciones de la tabla de claves ------------------------------------

pg_tests! {
	check_constraints_reject_inconsistent_rows => |backend| {
		let check = "23514";
		// el material solo existe mientras la clave es siguiente, activa o retirada
		let error = backend.exec(&raw_key('A', "ES256", "sig", "revoked", "")).await.expect_err("revocada con material");
		assert_eq!(sqlstate(&error), check);
		// uso incoherente con el algoritmo
		let error = backend.exec(&raw_key('B', "ES256", "enc", "active", "")).await.expect_err("uso");
		assert_eq!(sqlstate(&error), check);
		// algoritmo no admitido
		let error = backend.exec(&raw_key('C', "HS256", "sig", "active", "")).await.expect_err("alg");
		assert_eq!(sqlstate(&error), check);
		// kid con formato inválido
		let error = backend
			.exec(&raw_key('D', "ES256", "sig", "active", "").replace(&"D".repeat(43), "corto"))
			.await
			.expect_err("kid");
		assert_eq!(sqlstate(&error), check);
		// JWK con parámetros privados
		let error = backend
			.exec(&raw_key('E', "ES256", "sig", "active", "").replace("{\"kty\":\"EC\"}", "{\"kty\":\"EC\",\"d\":\"AQAB\"}"))
			.await
			.expect_err("jwk privado");
		assert_eq!(sqlstate(&error), check);
		// nonce de longitud incorrecta
		let error = backend
			.exec(&raw_key('F', "ES256", "sig", "active", "").replace("decode('000000000000000000000000','hex')", "decode('0000','hex')"))
			.await
			.expect_err("nonce");
		assert_eq!(sqlstate(&error), check);
		assert_eq!(backend.count("SELECT count(*) FROM keys").await, 0);
	},
}

// ---- Auditoría append-only (BR-010) ------------------------------------------

pg_tests! {
	the_audit_table_rejects_update_delete_and_truncate => |backend| {
		let key = active(Algorithm::Es256, 1, 100);
		let mut tx = backend.uow().begin().await.unwrap();
		tx.audit()
			.append(AuditEvent::from(&{
				let mut k = key.clone();
				k.pull_events().remove(0)
			}))
			.await
			.unwrap();
		tx.commit().await.unwrap();
		for sql in [
			"UPDATE audit_events SET alg = 'RS256'",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM audit_events").await, 1);
	},
	the_audit_table_enforces_a_consistent_actor => |backend| {
		let kid = "A".repeat(43);
		let base = |kind: &str, admin: &str| format!(
			"INSERT INTO audit_events (event_type, kid, alg, occurred_at, actor_kind, actor_administrator_id) \
			 VALUES ('key_revoked', '{kid}', 'ES256', now(), '{kind}', {admin})"
		);
		assert!(backend.exec(&base("administrator", "NULL")).await.is_err());
		assert!(backend.exec(&base("rotation_scheduler", "'admin-1'")).await.is_err());
		assert!(backend.exec(&base("otro", "NULL")).await.is_err());
		backend.exec(&base("administrator", "'admin-1'")).await.unwrap();
		backend.exec(&base("rotation_scheduler", "NULL")).await.unwrap();
	},
}

// ---- Custodia: nada en claro, solo descifra con la clave maestra -----------

fn cipher(seed: u8) -> AesGcmPrivateKeyCipher {
	AesGcmPrivateKeyCipher::new(&MasterKey::from_base64(&STANDARD.encode([seed; 32])).unwrap())
}

const PLAIN_MARKER: &str = "MATERIAL-PRIVADO-EN-CLARO-0123456789";

pg_tests! {
	the_private_material_is_stored_encrypted_and_only_decrypts_with_the_master_key => |backend| {
		// US-012 / FR-031 / NFR-001
		let public = jwk(Algorithm::EdDsa, 1);
		let kid = Kid::from_public_jwk(&public);
		let plain = PrivateKeyDer::new(PLAIN_MARKER.as_bytes().to_vec()).unwrap();
		let encrypted = cipher(1).encrypt(&kid, &plain).unwrap();
		let mut key = identity_provider::key_management::domain::Key::register_active(
			identity_provider::key_management::domain::NewKey {
				algorithm: Algorithm::EdDsa,
				public_jwk: public,
				private_key: encrypted,
				generated_at: ts(100),
			},
			Actor::RotationScheduler,
		)
		.unwrap();
		let mut tx = backend.uow().begin().await.unwrap();
		tx.keys().insert(&key).await.unwrap();
		for event in key.pull_events() {
			tx.audit().append(AuditEvent::from(&event)).await.unwrap();
		}
		tx.commit().await.unwrap();

		// ninguna tabla contiene el material en claro, ni en texto ni en hex
		let hex_marker: String = PLAIN_MARKER.bytes().map(|b| format!("{b:02x}")).collect();
		for table in ["keys", "audit_events"] {
			let row = backend
				.one(&format!("SELECT string_agg({table}::text, ' ') AS dump FROM {table}"))
				.await;
			let dump: String = row.try_get("", "dump").unwrap();
			assert!(!dump.contains(PLAIN_MARKER), "{table}");
			assert!(!dump.contains(&hex_marker), "{table}");
		}
		// solo se descifra con la clave maestra configurada
		let row = backend.one("SELECT private_nonce, private_ciphertext, private_format_version FROM keys").await;
		let nonce: Vec<u8> = row.try_get("", "private_nonce").unwrap();
		let ciphertext: Vec<u8> = row.try_get("", "private_ciphertext").unwrap();
		let version: i16 = row.try_get("", "private_format_version").unwrap();
		assert_eq!((nonce.len(), version), (12, 1));
		assert!(!ciphertext.windows(PLAIN_MARKER.len()).any(|w| w == PLAIN_MARKER.as_bytes()));
		let stored = backend.queries().private_material_sample().await.unwrap().unwrap();
		assert_eq!(stored.0, kid);
		assert_eq!(cipher(1).decrypt(&kid, &stored.1).unwrap().expose(), PLAIN_MARKER.as_bytes());
		assert!(cipher(2).decrypt(&kid, &stored.1).is_err());
	},
}

// ---- Arranque contra PostgreSQL (US-001, NFR-007, FR-033) --------------------

/// Generador determinista y rápido: cada instancia usa su rango de semillas.
struct SeededGenerator {
	next: AtomicU8,
}

#[async_trait]
impl KeyGenerator for SeededGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		tokio::task::yield_now().await;
		let seed = self.next.fetch_add(1, Ordering::SeqCst);
		Ok(GeneratedKeyPair {
			public_jwk: jwk(algorithm, seed),
			private_key: PrivateKeyDer::new(vec![seed; 48]).unwrap(),
		})
	}
}

fn bootstrap(
	backend: &PgBackend,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
) -> BootstrapKeys {
	BootstrapKeys::new(
		Arc::new(PostgresUnitOfWork::new(backend.pool.clone())),
		Arc::new(PostgresKeyQueries::new(backend.pool.clone())),
		generator,
		custody,
		Arc::new(SystemClock),
	)
}

fn custody(seed: u8) -> Custody {
	Custody::Available(Arc::new(cipher(seed)))
}

fn inventory(backend: &PgBackend) -> KeyInventory {
	KeyInventory::new(Arc::new(PostgresKeyQueries::new(backend.pool.clone())))
}

pg_tests! {
	two_instances_booting_together_leave_one_active_key_per_algorithm => |backend| {
		// NFR-007 / US-001: dos instancias comparten la base vacía
		let first = bootstrap(&backend, Arc::new(SeededGenerator { next: AtomicU8::new(1) }), custody(1));
		let second = bootstrap(&backend, Arc::new(SeededGenerator { next: AtomicU8::new(100) }), custody(1));
		let (a, b) = tokio::join!(first.run(), second.run());
		a.unwrap();
		b.unwrap();
		let keys = inventory(&backend).keys().await.unwrap();
		assert_eq!(keys.len(), 5);
		for algorithm in Algorithm::ALL {
			assert_eq!(keys.iter().filter(|k| k.algorithm == algorithm).count(), 1, "{algorithm:?}");
		}
		assert_eq!(inventory(&backend).audit_events().await.unwrap().len(), 10);
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE status = 'active'").await, 5);
	},
	the_real_generator_boots_stores_encrypted_keys_and_a_restart_changes_nothing => |backend| {
		// US-001 (FR-003, FR-004) + US-012 con RustCrypto real
		let real: Arc<dyn KeyGenerator> = Arc::new(RustCryptoKeyGenerator);
		let outcome = bootstrap(&backend, real.clone(), custody(1)).run().await.unwrap();
		let BootstrapOutcome::Ready { generated } = outcome else { panic!("Ready") };
		assert_eq!(generated.len(), 5);
		let keys = inventory(&backend).keys().await.unwrap();
		for view in &keys {
			assert!(view.public_jwk.is_valid_for(view.algorithm));
			assert_eq!(view.activated_at, Some(view.generated_at));
		}
		// kty / crv / tamaño según el algoritmo, tal como los guarda la fila
		let rsa_bits = backend
			.count("SELECT count(*) FROM keys WHERE kty = 'RSA' AND length(public_jwk->>'n') = 342")
			.await;
		assert_eq!(rsa_bits, 3, "tres claves RSA de 2048 bits (n de 256 bytes en base64url)");
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE crv = 'P-256' AND alg = 'ES256'").await, 1);
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE crv = 'Ed25519' AND alg = 'EdDSA'").await, 1);
		// reinicio con la misma clave maestra: nada nuevo
		let again = bootstrap(&backend, real, custody(1)).run().await.unwrap();
		assert_eq!(again, BootstrapOutcome::Ready { generated: vec![] });
		assert_eq!(inventory(&backend).keys().await.unwrap(), keys);
	},
	a_wrong_master_key_degrades_without_generating_or_changing_anything => |backend| {
		// FR-033
		let generator = Arc::new(SeededGenerator { next: AtomicU8::new(1) });
		bootstrap(&backend, generator.clone(), custody(1)).run().await.unwrap();
		let before = inventory(&backend).keys().await.unwrap();
		let events = inventory(&backend).audit_events().await.unwrap().len();
		let outcome = bootstrap(&backend, generator, custody(2)).run().await.unwrap();
		assert_eq!(outcome, BootstrapOutcome::Degraded(DegradedReason::MasterKeyRejected));
		assert_eq!(inventory(&backend).keys().await.unwrap(), before);
		assert_eq!(inventory(&backend).audit_events().await.unwrap().len(), events);
		// y sin clave maestra, igual
		let outcome = bootstrap(&backend, Arc::new(SeededGenerator { next: AtomicU8::new(50) }), Custody::Unavailable(DegradedReason::MasterKeyMissing))
			.run()
			.await
			.unwrap();
		assert_eq!(outcome, BootstrapOutcome::Degraded(DegradedReason::MasterKeyMissing));
		assert_eq!(inventory(&backend).keys().await.unwrap(), before);
	},
}

// ---- Errores de la base sin filtraciones (NFR-001) ---------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_storage_failure_does_not_leak_sql_or_material() {
	use identity_provider::key_management::application::ports::UnitOfWork;
	let Some(url) = test_database_url("a_storage_failure_does_not_leak_sql_or_material") else {
		return;
	};
	let backend = PgBackend::create_unmigrated(&url).await;
	// sin migrar no existen las tablas: el error es genérico, sin SQL ni valores
	let uow = PostgresUnitOfWork::new(backend.pool.clone());
	let mut tx = uow.begin().await.unwrap();
	let key = active(Algorithm::Es256, 1, 1);
	let error = tx.keys().insert(&key).await.expect_err("sin tablas");
	let rendered = format!("{error} {error:?}");
	assert!(matches!(
		error,
		identity_provider::shared_kernel::DomainError::Unavailable { .. }
	));
	for forbidden in ["INSERT", "keys", "private_ciphertext", "ababab"] {
		assert!(!rendered.contains(forbidden), "{forbidden} en {rendered}");
	}
	// la sesión ya no puede confirmar
	assert!(tx.commit().await.is_err());
}
