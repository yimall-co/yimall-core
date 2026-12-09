//! Pruebas que solo tienen sentido contra PostgreSQL real: el esquema
//! `idp_audit_and_security` y sus migraciones, índices únicos, restricciones
//! y el trigger de inmutabilidad. Se omiten sin `TEST_DATABASE_URL`.

use identity_provider::audit_and_security::domain::OriginContext;
use identity_provider::audit_and_security::infrastructure::postgres::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_in_schema, migrate, migration_count,
};

use super::backends::{PgBackend, sqlstate};
use super::support::{SUB_A, event, ip_subject, reuse_alert, store, store_alerts, threshold_alert};

const TABLES: [&str; 6] = [
	"central_events",
	"processed_events",
	"alerts",
	"ip_blocks",
	"webhook_deliveries",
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

/// INSERT crudo de una fila de `central_events`.
fn raw_event(
	id: &str,
	context: &str,
	kind: &str,
	extra_columns: &str,
	extra_values: &str,
) -> String {
	format!(
		"INSERT INTO central_events (source_event_id, source_context, event_type, occurred_at, \
		 stored_at, payload{extra_columns}) VALUES ('{id}', '{context}', '{kind}', now(), now(), \
		 '{{}}'::jsonb{extra_values})"
	)
}

const ID_A: &str = "00000000-0000-4000-8000-00000000000a";
const ID_B: &str = "00000000-0000-4000-8000-00000000000b";

// ---- Esquema aislado y migraciones (ADR-002, ADR-003) ----------------------

pg_tests! {
	everything_lives_in_the_context_schema_and_nothing_in_public => |backend| {
		let count = format!(
			"SELECT count(*) FROM pg_tables WHERE schemaname = '{}'",
			backend.schema
		);
		assert_eq!(backend.count(&count).await, 6);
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
		assert_eq!(migration_count(), 5);
		migrate(&backend.pool).await.unwrap();
		assert_eq!(backend.count(sql).await, 5);
	},
	the_context_schema_name_is_the_adr002_convention => |backend| {
		assert_eq!(SCHEMA, "idp_audit_and_security");
		assert_eq!(backend.pool.schema(), backend.schema);
		let error = connect_pool_in_schema(&backend.url, "public", PoolSettings::default())
			.await
			.err()
			.expect("public se rechaza");
		assert!(matches!(error, StorageInitError::InvalidSchema));
	},
}

// ---- Unicidad e idempotencia (FR-002) ----------------------------------------

pg_tests! {
	source_event_id_is_unique => |backend| {
		backend.exec(&raw_event(ID_A, "key-management", "key_revoked", "", "")).await.unwrap();
		let error = backend
			.exec(&raw_event(ID_A, "authentication", "login_failed", "", ""))
			.await
			.expect_err("identificador repetido");
		assert_eq!(sqlstate(&error), "23505");
		backend.exec(&raw_event(ID_B, "key-management", "key_revoked", "", "")).await.unwrap();
	},
	processed_events_are_unique_per_subscriber_and_event => |backend| {
		let insert = |subscriber: &str| {
			format!(
				"INSERT INTO processed_events (subscriber, event_id, processed_at) \
				 VALUES ('{subscriber}', '{ID_A}', now())"
			)
		};
		backend.exec(&insert("s1")).await.unwrap();
		backend.exec(&insert("s2")).await.unwrap();
		let error = backend.exec(&insert("s1")).await.expect_err("repetido");
		assert_eq!(sqlstate(&error), "23505");
	},
}

// ---- Restricciones de la tabla -----------------------------------------------

pg_tests! {
	check_constraints_reject_malformed_rows => |backend| {
		let check = "23514";
		for sql in [
			// contexto de origen desconocido
			raw_event(ID_A, "billing", "key_revoked", "", ""),
			// identificador de evento con formato inválido
			raw_event("no-es-un-uuid", "key-management", "key_revoked", "", ""),
			// tipo con caracteres no permitidos
			raw_event(ID_A, "key-management", "con espacio", "", ""),
			// sub con formato inválido
			raw_event(ID_A, "key-management", "key_revoked", ", sub", ", 'no-uuid'"),
			// client_id con espacios
			raw_event(ID_A, "key-management", "key_revoked", ", client_id", ", 'a b'"),
		] {
			let error = backend.exec(&sql).await.expect_err(&sql);
			assert_eq!(sqlstate(&error), check, "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM central_events").await, 0);
		// los opcionales válidos sí pasan
		backend
			.exec(&raw_event(
				ID_A,
				"authentication",
				"login_failed",
				", sub, client_id, ip",
				&format!(", '{SUB_A}', 'app-fletes', '203.0.113.7'"),
			))
			.await
			.unwrap();
	},
}

// ---- Inmutabilidad (FR-004) y retención (FR-005) -----------------------------

pg_tests! {
	the_copy_rejects_update_and_truncate_but_allows_the_retention_delete => |backend| {
		store(backend.uow(), &[event(1, OriginContext::KeyManagement, "key_revoked", 10, 10)]).await;
		for sql in [
			"UPDATE central_events SET event_type = 'otro'",
			"UPDATE central_events SET payload = '{}'::jsonb",
			"TRUNCATE central_events",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM central_events").await, 1);
		// la retención sí puede borrar
		backend.exec("DELETE FROM central_events").await.unwrap();
		assert_eq!(backend.count("SELECT count(*) FROM central_events").await, 0);
	},
}

// ---- Alertas: restricciones, unicidad e inmutabilidad (FR-016) -----------------

/// INSERT crudo de una fila de `alerts` con las columnas indicadas.
fn raw_alert(id: &str, columns: &str, values: &str) -> String {
	format!("INSERT INTO alerts (alert_id, raised_at{columns}) VALUES ('{id}', now(){values})")
}

const THRESHOLD_COLS: &str = ", detection_type, subject_kind, subject_value, window_start, \
	window_end, threshold_failures, threshold_distinct, observed_failures, observed_distinct";

pg_tests! {
	alert_id_is_unique_and_checks_reject_malformed_rows => |backend| {
		let ok = ", 'ip_many_accounts', 'ip', '203.0.113.7', now() - interval '15 minutes', now(), 50, 20, 50, 20"
			.to_owned();
		backend.exec(&raw_alert(ID_A, THRESHOLD_COLS, &ok)).await.unwrap();
		let duplicate = backend.exec(&raw_alert(ID_A, THRESHOLD_COLS, &ok)).await.expect_err("repetido");
		assert_eq!(sqlstate(&duplicate), "23505");
		let check = "23514";
		let bad_rows = [
			// tipo desconocido
			(THRESHOLD_COLS, ", 'otro', 'ip', 'x', now() - interval '1 minute', now(), 50, 20, 50, 20".to_owned()),
			// el tipo no corresponde a la clase de sujeto
			(THRESHOLD_COLS, ", 'ip_many_accounts', 'sub', '00000000-0000-4000-8000-000000000001', now() - interval '1 minute', now(), 50, 20, 50, 20".to_owned()),
			// de umbral sin ventana
			(THRESHOLD_COLS, ", 'ip_many_accounts', 'ip', '203.0.113.7', NULL, NULL, 50, 20, 50, 20".to_owned()),
			// observados por debajo del umbral
			(THRESHOLD_COLS, ", 'ip_many_accounts', 'ip', '203.0.113.7', now() - interval '1 minute', now(), 50, 20, 49, 20".to_owned()),
			// ventana invertida
			(THRESHOLD_COLS, ", 'ip_many_accounts', 'ip', '203.0.113.7', now(), now() - interval '1 minute', 50, 20, 50, 20".to_owned()),
			// por hecho con ventana
			(THRESHOLD_COLS, ", 'credential_reuse', 'client_id', 'app', now() - interval '1 minute', now(), 50, 20, 50, 20".to_owned()),
			// por hecho: client_id con espacios
			(", detection_type, subject_kind, subject_value", ", 'credential_reuse', 'client_id', 'a b'".to_owned()),
			// operativa sin clase
			(", detection_type, subject_kind, subject_value", ", 'operational_failure', 'kid', 'k-1'".to_owned()),
			// clase en una alerta que no es operativa
			(", detection_type, subject_kind, subject_value, operational_kind", ", 'credential_reuse', 'client_id', 'app', 'rotation_failure'".to_owned()),
			// id de alerta con formato inválido
			(", detection_type, subject_kind, subject_value", ", 'credential_reuse', 'client_id', 'app'".to_owned()),
		];
		for (index, (columns, values)) in bad_rows.iter().enumerate() {
			let id = if index == bad_rows.len() - 1 { "no-es-un-uuid".to_owned() } else { format!("00000000-0000-4000-8000-0000000001{index:02}") };
			let error = backend.exec(&raw_alert(&id, columns, values)).await.expect_err(values);
			assert_eq!(sqlstate(&error), check, "{values}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM alerts").await, 1);
	},
	alerts_reject_update_delete_and_truncate => |backend| {
		store_alerts(backend.uow(), &[
			threshold_alert(1, ip_subject("203.0.113.7"), 1_000),
			reuse_alert(2, "app-fletes", 2_000),
		]).await;
		for sql in [
			"UPDATE alerts SET detection_type = 'credential_reuse'",
			"UPDATE alerts SET raised_at = now()",
			"DELETE FROM alerts",
			"TRUNCATE alerts",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM alerts").await, 2);
	},
	alerts_keep_no_reference_to_the_source_event => |backend| {
		// el snapshot no guarda ni payloads ni el identificador del evento de origen
		let columns = backend
			.count(&format!(
				"SELECT count(*) FROM information_schema.columns \
				 WHERE table_schema = '{}' AND table_name = 'alerts' \
				 AND (column_name LIKE '%source%' OR column_name LIKE '%payload%')",
				backend.schema
			))
			.await;
		assert_eq!(columns, 0);
		let foreign_keys = backend
			.count(&format!(
				"SELECT count(*) FROM information_schema.table_constraints \
				 WHERE constraint_schema = '{}' AND constraint_type = 'FOREIGN KEY'",
				backend.schema
			))
			.await;
		assert_eq!(foreign_keys, 0);
	},
}

// ---- Bloqueos de IP y entregas al webhook (T-03) -----------------------------

const BLOCK_ID_A: &str = "00000000-0000-4000-8000-00000000b001";
const BLOCK_ID_B: &str = "00000000-0000-4000-8000-00000000b002";

fn raw_block(block_id: &str, ip: &str, alert_id: &str) -> String {
	format!(
		"INSERT INTO ip_blocks (block_id, ip, alert_id, started_at, expires_at) \
		 VALUES ('{block_id}', '{ip}', '{alert_id}', now(), now() + interval '1 hour')"
	)
}

pg_tests! {
	ip_blocks_allow_one_open_block_per_ip_and_need_an_existing_alert => |backend| {
		store_alerts(backend.uow(), &[
			threshold_alert(1, ip_subject("203.0.113.7"), 1_000),
		]).await;
		let alert = "00000000-0000-4000-8000-000000000001";
		backend.exec(&raw_block(BLOCK_ID_A, "203.0.113.7", alert)).await.unwrap();
		let second_open = backend
			.exec(&raw_block(BLOCK_ID_B, "203.0.113.7", alert))
			.await
			.expect_err("un solo tramo abierto por IP");
		assert_eq!(sqlstate(&second_open), "23505");
		let no_alert = backend
			.exec(&raw_block(BLOCK_ID_B, "203.0.113.8", "00000000-0000-4000-8000-0000000000ff"))
			.await
			.expect_err("la alerta debe existir");
		assert_eq!(sqlstate(&no_alert), "23503");
		assert_eq!(backend.count("SELECT count(*) FROM ip_blocks").await, 1);
	},
	ip_blocks_keep_their_history => |backend| {
		store_alerts(backend.uow(), &[
			threshold_alert(1, ip_subject("203.0.113.7"), 1_000),
		]).await;
		backend
			.exec(&raw_block(BLOCK_ID_A, "203.0.113.7", "00000000-0000-4000-8000-000000000001"))
			.await
			.unwrap();
		for sql in [
			"DELETE FROM ip_blocks",
			"TRUNCATE ip_blocks",
			"UPDATE ip_blocks SET ip = '203.0.113.9'",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		// reiniciar el tramo abierto sí se permite
		backend
			.exec("UPDATE ip_blocks SET expires_at = expires_at + interval '10 minutes'")
			.await
			.unwrap();
		backend
			.exec("UPDATE ip_blocks SET ended_at = now(), end_cause = 'unblocked'")
			.await
			.unwrap();
		let after_end = backend
			.exec("UPDATE ip_blocks SET expires_at = expires_at + interval '1 minute'")
			.await
			.expect_err("un bloqueo terminado no se modifica");
		assert_eq!(sqlstate(&after_end), "23000");
	},
	webhook_deliveries_are_one_per_alert_and_never_deleted => |backend| {
		store_alerts(backend.uow(), &[
			threshold_alert(1, ip_subject("203.0.113.7"), 1_000),
		]).await;
		let alert = "00000000-0000-4000-8000-000000000001";
		let insert = format!(
			"INSERT INTO webhook_deliveries (alert_id, body, created_at, next_attempt_at) \
			 VALUES ('{alert}', '{{}}', now(), now())"
		);
		backend.exec(&insert).await.unwrap();
		let duplicate = backend.exec(&insert).await.expect_err("una por alerta");
		assert_eq!(sqlstate(&duplicate), "23505");
		let orphan = backend
			.exec(
				"INSERT INTO webhook_deliveries (alert_id, body, created_at, next_attempt_at) \
				 VALUES ('00000000-0000-4000-8000-0000000000ff', '{}', now(), now())",
			)
			.await
			.expect_err("la alerta debe existir");
		assert_eq!(sqlstate(&orphan), "23503");
		for sql in ["DELETE FROM webhook_deliveries", "TRUNCATE webhook_deliveries"] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		backend
			.exec("UPDATE webhook_deliveries SET failed_attempts = 1, next_attempt_at = now()")
			.await
			.unwrap();
		backend
			.exec("UPDATE webhook_deliveries SET delivered_at = now()")
			.await
			.unwrap();
		let after = backend
			.exec("UPDATE webhook_deliveries SET failed_attempts = 2")
			.await
			.expect_err("una confirmada no cambia");
		assert_eq!(sqlstate(&after), "23000");
	},
}
