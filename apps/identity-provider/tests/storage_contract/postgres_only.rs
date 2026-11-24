//! Pruebas que solo tienen sentido contra PostgreSQL real: el trigger de
//! auditoría, las migraciones, las restricciones del esquema y los errores
//! de la base. Se omiten sin `TEST_DATABASE_URL`.

use std::time::Duration;

use identity_provider::client_registry::application::ports::UnitOfWork;
use identity_provider::client_registry::domain::{Actor, AuditEventType, AuditSubject};
use identity_provider::client_registry::infrastructure::postgres::{
	MIGRATIONS, PoolSettings, PostgresUnitOfWork, connect_pool, migrate,
};
use identity_provider::shared_kernel::DomainError;

use super::backends::PgBackend;
use super::support::{CLIENT_A, audit_event, client_id, simple_client, token};

/// SQLSTATE de un error de la base (vacío si no lo hay).
fn sqlstate(error: &postgres::Error) -> String {
	error
		.code()
		.map_or_else(String::new, |state| state.code().to_owned())
}

fn seed_audit_event(backend: &PgBackend) {
	let mut tx = backend.uow().begin().unwrap();
	tx.audit()
		.append(audit_event(
			AuditEventType::ClientRegistered,
			100,
			Actor::Integrator,
			AuditSubject::Client(client_id(CLIENT_A)),
		))
		.unwrap();
	tx.commit().unwrap();
}

macro_rules! pg_tests {
	($($name:ident => |$backend:ident| $body:block),+ $(,)?) => {
		$(
			#[test]
			fn $name() {
				let Some($backend) = PgBackend::connect_or_skip(stringify!($name)) else {
					return;
				};
				$body
			}
		)+
	};
}

pg_tests! {
	// NFR-005: la base rechaza UPDATE, DELETE y TRUNCATE sobre la auditoría
	nfr005_the_audit_table_rejects_update_delete_and_truncate => |backend| {
		seed_audit_event(&backend);
		let mut raw = backend.raw();
		for statement in [
			"UPDATE audit_events SET event_type = 'client_revoked'",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			let error = raw.batch_execute(statement).expect_err(statement);
			assert_eq!(sqlstate(&error), "23000", "{statement}");
			assert!(
				error.to_string().contains("append-only") || error.as_db_error().is_some_and(
					|db| db.message().contains("append-only")
				),
				"{statement}"
			);
		}
		let remaining = raw
			.query_one("SELECT count(*) FROM audit_events", &[])
			.unwrap()
			.get::<_, i64>(0);
		assert_eq!(remaining, 1, "el evento se conserva");
		// y se puede seguir añadiendo
		seed_audit_event(&backend);
		assert_eq!(backend.queries().list_audit_events().unwrap().len(), 2);
	},

	// las migraciones son idempotentes contra la base real
	migrations_are_idempotent_on_a_real_database => |backend| {
		// el fixture ya migró una vez; repetir no aplica nada
		let report = migrate(&backend.pool).expect("segunda ejecución");
		assert!(report.applied.is_empty());
		assert_eq!(report.already_applied, MIGRATIONS.len());
		let mut raw = backend.raw();
		let rows = raw
			.query("SELECT version, name, checksum FROM schema_migrations ORDER BY version", &[])
			.unwrap();
		assert_eq!(rows.len(), MIGRATIONS.len());
		for (row, migration) in rows.iter().zip(MIGRATIONS) {
			assert_eq!(row.get::<_, i64>(0), migration.version);
			assert_eq!(row.get::<_, String>(1), migration.name);
			assert_eq!(row.get::<_, String>(2), migration.checksum());
		}
	},

	// una migración editada después de aplicarse se rechaza
	an_edited_migration_is_detected_on_a_real_database => |backend| {
		let mut raw = backend.raw();
		raw.batch_execute("UPDATE schema_migrations SET checksum = 'otra' WHERE version = 1")
			.unwrap();
		assert!(migrate(&backend.pool).is_err());
	},

	// dos arranques simultáneos no se pisan (candado de migraciones)
	concurrent_migrations_do_not_collide => |backend| {
		let mut raw = backend.raw();
		raw.batch_execute("DROP TABLE schema_migrations; DROP TABLE registration_attempts; DROP TABLE audit_events; DROP FUNCTION audit_events_reject_change(); DROP TABLE initial_access_tokens; DROP TABLE clients;")
			.unwrap();
		let results: Vec<_> = std::thread::scope(|scope| {
			let handles: Vec<_> = (0..4).map(|_| scope.spawn(|| migrate(&backend.pool))).collect();
			handles.into_iter().map(|h| h.join().expect("sin pánico")).collect()
		});
		let applied: usize = results
			.iter()
			.map(|result| result.as_ref().expect("migración").applied.len())
			.sum();
		assert_eq!(applied, MIGRATIONS.len(), "cada migración se aplica una sola vez");
	},

	// el esquema rechaza filas inválidas aunque el dominio no las produzca
	the_schema_constraints_reject_invalid_rows => |backend| {
		let mut raw = backend.raw();
		let valid_metadata = "'{}'::jsonb";
		let cases = [
			// client_id de 29 caracteres (NFR-007)
			format!("INSERT INTO clients VALUES ('{}', 'active', 'third_party', 'open', now(), NULL, '\\x01', {valid_metadata})", "a".repeat(29)),
			// client_id de 37 caracteres
			format!("INSERT INTO clients VALUES ('{}', 'active', 'third_party', 'open', now(), NULL, '\\x01', {valid_metadata})", "a".repeat(37)),
			// client_id no alfanumérico
			format!("INSERT INTO clients VALUES ('{}-', 'active', 'third_party', 'open', now(), NULL, '\\x01', {valid_metadata})", "a".repeat(30)),
			// estado, nivel y origen fuera de los enumerados
			format!("INSERT INTO clients VALUES ('{}', 'bogus', 'third_party', 'open', now(), NULL, '\\x01', {valid_metadata})", "b".repeat(30)),
			format!("INSERT INTO clients VALUES ('{}', 'active', 'bogus', 'open', now(), NULL, '\\x01', {valid_metadata})", "c".repeat(30)),
			format!("INSERT INTO clients VALUES ('{}', 'active', 'third_party', 'bogus', now(), NULL, '\\x01', {valid_metadata})", "d".repeat(30)),
			// metadatos que no son un objeto
			format!("INSERT INTO clients VALUES ('{}', 'active', 'third_party', 'open', now(), NULL, '\\x01', '[]'::jsonb)", "e".repeat(30)),
			// token usado y revocado a la vez
			"INSERT INTO initial_access_tokens VALUES ('iat-x', '\\x01', now(), now() + interval '1 day', now(), now())".to_owned(),
			// vence antes de emitirse
			"INSERT INTO initial_access_tokens VALUES ('iat-y', '\\x02', now(), now() - interval '1 day', NULL, NULL)".to_owned(),
			// evento de auditoría con tipo desconocido; actor cliente sin client_id
			"INSERT INTO audit_events (event_type, occurred_at, actor_kind, subject_kind, subject_id) VALUES ('bogus', now(), 'administrator', 'client', 'x')".to_owned(),
			"INSERT INTO audit_events (event_type, occurred_at, actor_kind, subject_kind, subject_id) VALUES ('client_revoked', now(), 'client', 'client', 'x')".to_owned(),
		];
		for statement in &cases {
			let error = raw.batch_execute(statement).expect_err(statement);
			assert_eq!(sqlstate(&error), "23514", "debía violar un CHECK: {statement}");
		}
		// el hash del token es único (D-33)
		raw.batch_execute("INSERT INTO initial_access_tokens VALUES ('iat-1', '\\x0a', now(), now() + interval '1 day', NULL, NULL)").unwrap();
		let error = raw
			.batch_execute("INSERT INTO initial_access_tokens VALUES ('iat-2', '\\x0a', now(), now() + interval '1 day', NULL, NULL)")
			.expect_err("hash repetido");
		assert_eq!(sqlstate(&error), "23505");
	},

	// NFR-002 / NFR-009: lo guardado son hashes; ninguna columna de texto del
	// cliente contiene su valor en claro
	nfr002_nfr009_only_hashes_are_stored => |backend| {
		let mut tx = backend.uow().begin().unwrap();
		tx.clients().insert(&simple_client(CLIENT_A, 1000)).unwrap();
		tx.initial_access_tokens().insert(&token("iat-nfr", 7, 1000)).unwrap();
		tx.commit().unwrap();
		let mut raw = backend.raw();
		let secret: Vec<u8> = raw
			.query_one("SELECT secret_hash FROM clients", &[])
			.unwrap()
			.get(0);
		assert_eq!(secret, vec![1_u8; 32], "se guarda el hash que entregó el dominio");
		let token_hash: Vec<u8> = raw
			.query_one("SELECT token_hash FROM initial_access_tokens", &[])
			.unwrap()
			.get(0);
		assert_eq!(token_hash, vec![7_u8; 32]);
		// la columna de metadatos no tiene miembros de secretos
		let metadata: serde_json::Value = raw
			.query_one("SELECT metadata FROM clients", &[])
			.unwrap()
			.get(0);
		for forbidden in ["client_secret", "registration_access_token", "password"] {
			assert!(metadata.get(forbidden).is_none(), "{forbidden}");
		}
	},

	// NFR-003: un error de la base es Unavailable y no copia SQL ni valores
	database_errors_become_unavailable_without_sql_or_values => |backend| {
		backend
			.raw()
			.batch_execute("ALTER TABLE audit_events RENAME TO audit_renamed")
			.unwrap();
		let mut tx = backend.uow().begin().unwrap();
		let error = tx
			.audit()
			.append(audit_event(
				AuditEventType::ClientRegistered,
				100,
				Actor::Integrator,
				AuditSubject::Client(client_id(CLIENT_A)),
			))
			.expect_err("la tabla ya no existe");
		let DomainError::Unavailable { detail } = &error else {
			panic!("debía ser Unavailable: {error:?}");
		};
		assert!(detail.contains("42P01"), "solo el SQLSTATE: {detail}");
		for leaked in ["audit_events", "audit_renamed", "INSERT", "client_registered", CLIENT_A] {
			assert!(!detail.contains(leaked), "{leaked} en {detail}");
		}
	},

	// una sentencia fallida deja la transacción abortada: `commit` no puede
	// «confirmar» en silencio lo que PostgreSQL ya descartó
	a_failed_statement_prevents_the_commit => |backend| {
		backend
			.raw()
			.batch_execute("ALTER TABLE audit_events RENAME TO audit_renamed")
			.unwrap();
		let mut tx = backend.uow().begin().unwrap();
		tx.clients().insert(&simple_client(CLIENT_A, 1000)).unwrap();
		assert!(tx
			.audit()
			.append(audit_event(
				AuditEventType::ClientRegistered,
				100,
				Actor::Integrator,
				AuditSubject::Client(client_id(CLIENT_A)),
			))
			.is_err());
		let outcome = tx.commit();
		assert!(matches!(outcome, Err(DomainError::Unavailable { .. })), "{outcome:?}");
		let count: i64 = backend
			.raw()
			.query_one("SELECT count(*) FROM clients", &[])
			.unwrap()
			.get(0);
		assert_eq!(count, 0, "el cliente tampoco se guardó (FR-001, FR-009)");
	},

	// con el pool agotado `begin` no se cuelga: falla con Unavailable
	an_exhausted_pool_makes_begin_fail_instead_of_hanging => |backend| {
		let pool = connect_pool(
			backend.config.clone(),
			PoolSettings { max_size: 1, connection_timeout: Duration::from_millis(300) },
		)
		.expect("pool de una conexión");
		let uow = PostgresUnitOfWork::new(pool);
		let held = uow.begin().expect("primera transacción");
		assert!(matches!(uow.begin(), Err(DomainError::Unavailable { .. })));
		drop(held);
		// al soltarla la conexión vuelve limpia al pool
		assert!(uow.begin().is_ok());
	},

	// soltar una transacción con una fila bloqueada libera el bloqueo
	dropping_a_transaction_releases_its_row_locks => |backend| {
		let mut tx = backend.uow().begin().unwrap();
		tx.initial_access_tokens().insert(&token("iat-lock", 9, 1000)).unwrap();
		tx.commit().unwrap();
		let mut holder = backend.uow().begin().unwrap();
		let hash = super::support::token_hash(9);
		assert!(holder.initial_access_tokens().find_by_hash(&hash).unwrap().is_some());
		drop(holder);
		let mut next = backend.uow().begin().unwrap();
		assert!(next.initial_access_tokens().find_by_hash(&hash).unwrap().is_some());
	},
}
