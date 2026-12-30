//! Pruebas que solo tienen sentido contra PostgreSQL real: el esquema
//! `idp_client_registry` y sus migraciones, el trigger de auditoría, las
//! restricciones del esquema y los errores de la base. Se omiten sin
//! `TEST_DATABASE_URL`.

use std::time::Duration;

use identity_provider::client_registry::application::ports::UnitOfWork;
use identity_provider::client_registry::domain::{Actor, AuditEventType, AuditSubject};
use identity_provider::client_registry::infrastructure::postgres::{
	PoolSettings, PostgresUnitOfWork, SCHEMA, connect_pool_from_url, connect_pool_in_schema,
	migrate, migration_count,
};
use identity_provider::shared_kernel::DomainError;
use sea_orm::ConnectionTrait;

use super::backends::{PgBackend, sqlstate, test_database_url};
use super::support::{CLIENT_A, audit_event, client_id, simple_client, token};

const TABLES: [&str; 7] = [
	"clients",
	"initial_access_tokens",
	"audit_events",
	"registration_attempts",
	"outbox",
	"outbox_confirmations",
	"outbox_failed_events",
];

async fn seed_audit_event(backend: &PgBackend) {
	let mut tx = backend.uow().begin().await.unwrap();
	tx.audit()
		.append(audit_event(
			AuditEventType::ClientRegistered,
			100,
			Actor::Integrator,
			AuditSubject::Client(client_id(CLIENT_A)),
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
}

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

// ---- Esquema aislado y migraciones (ADR-002, ADR-003) ----------------------

/// Tablas del esquema dado (incluye `seaql_migrations`).
fn tables_in(schema: &str) -> String {
	format!("SELECT count(*) FROM pg_tables WHERE schemaname = '{schema}'")
}

pg_tests! {
	// ADR-002: nada de lo nuestro queda en `public`; tablas, historial y
	// función del trigger viven en el esquema del contexto
	nothing_is_created_in_public_after_migrating => |backend| {
		let schema = &backend.schema;
		for table in TABLES.iter().chain(&["seaql_migrations"]) {
			assert_eq!(
				backend.count(&format!(
					"SELECT count(*) FROM pg_tables WHERE tablename = '{table}' AND schemaname = '{schema}'"
				)).await,
				1,
				"{table} debe estar en {schema}"
			);
			assert_eq!(
				backend.count(&format!(
					"SELECT count(*) FROM pg_tables WHERE tablename = '{table}' AND schemaname = 'public'"
				)).await,
				0,
				"{table} no debe estar en public"
			);
		}
		assert_eq!(
			backend.count(
				"SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
				 WHERE p.proname = 'audit_events_reject_change' AND n.nspname = 'public'"
			).await,
			0
		);
		// tablas de negocio + historial, y nada más
		assert_eq!(backend.count(&tables_in(schema)).await, 8);
		// las secuencias de bigserial también caen en el esquema
		assert_eq!(
			backend.count(&format!(
				"SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
				 WHERE c.relkind = 'S' AND n.nspname = '{schema}'"
			)).await,
			4
		);
	},

	// la conexión fija el `search_path` al esquema del contexto
	the_connection_pins_the_search_path_to_the_context_schema => |backend| {
		let schema = backend.schema.clone();
		let row = backend.one("SELECT current_schema()::text AS s, current_setting('search_path') AS p").await;
		assert_eq!(row.try_get::<String>("", "s").unwrap(), schema);
		assert_eq!(row.try_get::<String>("", "p").unwrap().trim_matches('"'), schema);
		// con ese `search_path` restringido las sentencias sin calificar
		// funcionan sobre las tablas del contexto...
		assert_eq!(backend.count("SELECT count(*) FROM clients").await, 0);
		// ...y no ven tablas de otros esquemas (no están en la ruta)
		let other = format!("{schema}_other");
		backend.exec(&format!("CREATE SCHEMA \"{other}\"; CREATE TABLE \"{other}\".probe (x int)")).await.unwrap();
		let outcome = backend.exec("SELECT 1 FROM probe").await;
		backend.exec(&format!("DROP SCHEMA \"{other}\" CASCADE")).await.unwrap();
		assert_eq!(sqlstate(&outcome.expect_err("fuera del search_path")), "42P01");
	},

	// el historial vive en el esquema y registra las tres migraciones
	migrations_are_idempotent_on_a_real_database => |backend| {
		// el fixture ya migró una vez; repetir no aplica nada
		migrate(&backend.pool).await.expect("segunda ejecución");
		let applied = backend
			.count(&format!(
				"SELECT count(*) FROM \"{}\".seaql_migrations",
				backend.schema
			))
			.await;
		assert_eq!(applied, i64::try_from(migration_count()).unwrap());
		assert_eq!(migration_count(), 5);
	},

	// una base más adelantada que el código (migración aplicada que este
	// binario no conoce) se rechaza en vez de ignorarse
	a_database_ahead_of_the_code_is_refused => |backend| {
		backend
			.exec("INSERT INTO seaql_migrations (version, applied_at) VALUES ('m99999999_000001_future', 1)")
			.await
			.unwrap();
		assert!(migrate(&backend.pool).await.is_err());
	},

	// dos arranques simultáneos no se pisan (candado de migraciones) y el
	// esquema se vuelve a crear si falta
	concurrent_migrations_do_not_collide => |backend| {
		backend.exec(&format!("DROP SCHEMA \"{}\" CASCADE", backend.schema)).await.unwrap();
		let results = tokio::join!(
			migrate(&backend.pool),
			migrate(&backend.pool),
			migrate(&backend.pool),
			migrate(&backend.pool),
		);
		for result in [results.0, results.1, results.2, results.3] {
			result.expect("migración");
		}
		assert_eq!(backend.count(&tables_in(&backend.schema)).await, 8);
		assert_eq!(
			backend.count(&format!("SELECT count(*) FROM \"{}\".seaql_migrations", backend.schema)).await,
			i64::try_from(migration_count()).unwrap(),
			"cada migración se aplica una sola vez"
		);
	},

	// NFR-002 / NFR-009: el esquema no tiene columnas con secretos en claro
	nfr002_nfr009_no_column_holds_a_plaintext_secret => |backend| {
		let schema = &backend.schema;
		let rows = backend
			.pool
			.connection()
			.query_all_raw(sea_orm::Statement::from_string(
				sea_orm::DbBackend::Postgres,
				format!("SELECT column_name::text AS c FROM information_schema.columns WHERE table_schema = '{schema}' AND table_name <> 'seaql_migrations'"),
			))
			.await
			.unwrap();
		let columns: Vec<String> = rows.iter().map(|r| r.try_get("", "c").unwrap()).collect();
		for expected in ["secret_hash", "registration_token_hash", "token_hash"] {
			assert!(columns.iter().any(|c| c == expected), "{expected}");
		}
		for forbidden in [
			"client_secret",
			"secret",
			"token",
			"registration_access_token",
			"initial_access_token",
			"access_token",
			"password",
		] {
			assert!(!columns.iter().any(|c| c == forbidden), "{forbidden}");
		}
	},

	// NFR-005: la migración de auditoría instala los triggers append-only
	nfr005_the_audit_migration_installs_the_append_only_triggers => |backend| {
		assert_eq!(
			backend.count(
				"SELECT count(*) FROM pg_trigger WHERE tgrelid = 'audit_events'::regclass AND NOT tgisinternal"
			).await,
			2
		);
	},

	// NFR-005: la base rechaza UPDATE, DELETE y TRUNCATE sobre la auditoría
	nfr005_the_audit_table_rejects_update_delete_and_truncate => |backend| {
		seed_audit_event(&backend).await;
		for statement in [
			"UPDATE audit_events SET event_type = 'client_revoked'",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			let error = backend.exec(statement).await.expect_err(statement);
			assert_eq!(sqlstate(&error), "23000", "{statement}");
			assert!(error.to_string().contains("append-only"), "{statement}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM audit_events").await, 1, "el evento se conserva");
		// y se puede seguir añadiendo
		seed_audit_event(&backend).await;
		assert_eq!(backend.queries().list_audit_events().await.unwrap().len(), 2);
	},

	// el esquema rechaza filas inválidas aunque el dominio no las produzca
	the_schema_constraints_reject_invalid_rows => |backend| {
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
			let error = backend.exec(statement).await.expect_err(statement);
			assert_eq!(sqlstate(&error), "23514", "debía violar un CHECK: {statement}");
		}
		// el hash del token es único (D-33)
		backend.exec("INSERT INTO initial_access_tokens VALUES ('iat-1', '\\x0a', now(), now() + interval '1 day', NULL, NULL)").await.unwrap();
		let error = backend
			.exec("INSERT INTO initial_access_tokens VALUES ('iat-2', '\\x0a', now(), now() + interval '1 day', NULL, NULL)")
			.await
			.expect_err("hash repetido");
		assert_eq!(sqlstate(&error), "23505");
	},

	// NFR-002 / NFR-009: lo guardado son hashes; ninguna columna de texto del
	// cliente contiene su valor en claro
	nfr002_nfr009_only_hashes_are_stored => |backend| {
		let mut tx = backend.uow().begin().await.unwrap();
		tx.clients().insert(&simple_client(CLIENT_A, 1000)).await.unwrap();
		tx.initial_access_tokens().insert(&token("iat-nfr", 7, 1000)).await.unwrap();
		tx.commit().await.unwrap();
		let secret: Vec<u8> = backend.one("SELECT secret_hash FROM clients").await.try_get_by_index(0).unwrap();
		assert_eq!(secret, vec![1_u8; 32], "se guarda el hash que entregó el dominio");
		let token_hash: Vec<u8> = backend.one("SELECT token_hash FROM initial_access_tokens").await.try_get_by_index(0).unwrap();
		assert_eq!(token_hash, vec![7_u8; 32]);
		// la columna de metadatos no tiene miembros de secretos
		let metadata: serde_json::Value = backend.one("SELECT metadata FROM clients").await.try_get_by_index(0).unwrap();
		for forbidden in ["client_secret", "registration_access_token", "password"] {
			assert!(metadata.get(forbidden).is_none(), "{forbidden}");
		}
	},

	// NFR-003: un error de la base es Unavailable y no copia SQL ni valores
	database_errors_become_unavailable_without_sql_or_values => |backend| {
		backend.exec("ALTER TABLE audit_events RENAME TO audit_renamed").await.unwrap();
		let mut tx = backend.uow().begin().await.unwrap();
		let error = tx.audit()
			.append(audit_event(
				AuditEventType::ClientRegistered,
				100,
				Actor::Integrator,
				AuditSubject::Client(client_id(CLIENT_A)),
			))
			.await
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
		backend.exec("ALTER TABLE audit_events RENAME TO audit_renamed").await.unwrap();
		let mut tx = backend.uow().begin().await.unwrap();
		tx.clients().insert(&simple_client(CLIENT_A, 1000)).await.unwrap();
		assert!(tx
			.audit()
			.append(audit_event(
				AuditEventType::ClientRegistered,
				100,
				Actor::Integrator,
				AuditSubject::Client(client_id(CLIENT_A)),
			))
			.await
			.is_err());
		let outcome = tx.commit().await;
		assert!(matches!(outcome, Err(DomainError::Unavailable { .. })), "{outcome:?}");
		assert_eq!(
			backend.count("SELECT count(*) FROM clients").await,
			0,
			"el cliente tampoco se guardó (FR-001, FR-009)"
		);
	},

	// con el pool agotado `begin` no se cuelga: falla con Unavailable
	an_exhausted_pool_makes_begin_fail_instead_of_hanging => |backend| {
		let pool = connect_pool_in_schema(
			&backend.url,
			&backend.schema,
			PoolSettings { max_size: 1, connection_timeout: Duration::from_millis(300) },
		)
		.await
		.expect("pool de una conexión");
		let uow = PostgresUnitOfWork::new(pool);
		let held = uow.begin().await.expect("primera transacción");
		assert!(matches!(uow.begin().await, Err(DomainError::Unavailable { .. })));
		drop(held);
		// al soltarla la conexión vuelve limpia al pool
		assert!(uow.begin().await.is_ok());
	},

	// soltar una transacción con una fila bloqueada libera el bloqueo
	dropping_a_transaction_releases_its_row_locks => |backend| {
		let mut tx = backend.uow().begin().await.unwrap();
		tx.initial_access_tokens().insert(&token("iat-lock", 9, 1000)).await.unwrap();
		tx.commit().await.unwrap();
		let mut holder = backend.uow().begin().await.unwrap();
		let hash = super::support::token_hash(9);
		assert!(holder.initial_access_tokens().find_by_hash(&hash).await.unwrap().is_some());
		drop(holder);
		let mut next = backend.uow().begin().await.unwrap();
		assert!(next.initial_access_tokens().find_by_hash(&hash).await.unwrap().is_some());
	},
}

// ADR-002: con el esquema por defecto (`idp_client_registry`) la tabla de
// migraciones y las tablas quedan dentro y nada en `public`. Solo corre si
// ese esquema no existe aún en la base de pruebas, y lo borra al terminar
// (no toca datos de nadie).
#[tokio::test(flavor = "multi_thread")]
async fn the_default_schema_holds_tables_and_migration_history_and_public_stays_clean() {
	let Some(url) = test_database_url("the_default_schema_holds_tables_and_migration_history")
	else {
		return;
	};
	let pool = connect_pool_from_url(&url, PoolSettings::default())
		.await
		.expect("pool");
	let db = pool.connection();
	use sea_orm::{DbBackend, Statement};
	let count = |sql: String| async move {
		db.query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
			.await
			.unwrap()
			.unwrap()
			.try_get_by_index::<i64>(0)
			.unwrap()
	};
	if count(format!(
		"SELECT count(*) FROM pg_namespace WHERE nspname = '{SCHEMA}'"
	))
	.await
		!= 0
	{
		eprintln!("OMITIDA: el esquema {SCHEMA} ya existe en la base de pruebas");
		return;
	}
	let public_before =
		count("SELECT count(*) FROM pg_tables WHERE schemaname = 'public'".to_owned()).await;
	// el esquema no existe: la migración lo crea (también `seaql_migrations`)
	migrate(&pool).await.expect("migraciones");
	let in_schema = count(format!(
		"SELECT count(*) FROM pg_tables WHERE schemaname = '{SCHEMA}'"
	))
	.await;
	let history = count(format!(
		"SELECT count(*) FROM pg_tables WHERE schemaname = '{SCHEMA}' AND tablename = 'seaql_migrations'"
	))
	.await;
	let public_after =
		count("SELECT count(*) FROM pg_tables WHERE schemaname = 'public'".to_owned()).await;
	db.execute_unprepared(&format!("DROP SCHEMA \"{SCHEMA}\" CASCADE"))
		.await
		.unwrap();
	assert_eq!(in_schema, 8);
	assert_eq!(history, 1);
	assert_eq!(public_after, public_before, "no se creó nada en public");
}
