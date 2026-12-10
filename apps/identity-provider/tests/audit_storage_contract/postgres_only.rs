//! Pruebas que solo tienen sentido contra PostgreSQL real: el esquema
//! `idp_audit_and_security` y sus migraciones, índices únicos, restricciones
//! y el trigger de inmutabilidad. Se omiten sin `TEST_DATABASE_URL`.

use identity_provider::audit_and_security::domain::OriginContext;
use identity_provider::audit_and_security::infrastructure::postgres::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_in_schema, migrate, migration_count,
};

use super::backends::{PgBackend, sqlstate};
use super::support::{SUB_A, event, ip_subject, reuse_alert, store, store_alerts, threshold_alert};

const TABLES: [&str; 10] = [
	"central_events",
	"processed_events",
	"alerts",
	"ip_blocks",
	"webhook_deliveries",
	"streams",
	"pending_sets",
	"account_client_ids",
	"audit_events",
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
		assert_eq!(backend.count(&count).await, 10);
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
		assert_eq!(migration_count(), 11);
		migrate(&backend.pool).await.unwrap();
		assert_eq!(backend.count(sql).await, 11);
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
			// Desde T-03 `ip_blocks` y `webhook_deliveries` referencian a
			// `alerts`: PostgreSQL rechaza el TRUNCATE antes que el trigger
			// (0A000, «cannot truncate a table referenced in a foreign key»).
			let code = sqlstate(&error);
			let rejected = if sql.starts_with("TRUNCATE") {
				code == "0A000" || code == "23000"
			} else {
				code == "23000"
			};
			assert!(rejected, "{sql}: {code}");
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
				 WHERE constraint_schema = '{}' AND table_name = 'alerts' \
				 AND constraint_type = 'FOREIGN KEY'",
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
	streams_enforce_their_shape_and_one_per_client => |backend| {
		let insert = |client: &str, method: &str, endpoint: &str, events: &str, status: &str,
			admin: &str, from: &str| format!(
			"INSERT INTO streams (client_id, delivery_method, endpoint_url, events_requested, \
			 status, disabled_by_admin, suspended_from, created_at, updated_at) \
			 VALUES ('{client}', '{method}', {endpoint}, '{events}'::jsonb, '{status}', \
			 {admin}, {from}, now(), now())"
		);
		let https = "'https://fletes.co/ssf'";
		let good = insert("app-fletes", "push", https, "[\"a\"]", "enabled", "false", "NULL");
		backend.exec(&good).await.unwrap();
		// BR-012: un stream por client_id
		let duplicate = backend.exec(&good).await.expect_err("único por cliente");
		assert_eq!(sqlstate(&duplicate), "23505");
		// restricciones CHECK (23514)
		for (label, sql) in [
			("push sin endpoint", insert("c1", "push", "NULL", "[\"a\"]", "enabled", "false", "NULL")),
			("push con http", insert("c2", "push", "'http://fletes.co'", "[\"a\"]", "enabled", "false", "NULL")),
			("poll con endpoint", insert("c3", "poll", https, "[\"a\"]", "enabled", "false", "NULL")),
			("método desconocido", insert("c4", "smtp", "NULL", "[\"a\"]", "enabled", "false", "NULL")),
			("estado desconocido", insert("c5", "poll", "NULL", "[\"a\"]", "activo", "false", "NULL")),
			("eventos no es arreglo", insert("c6", "poll", "NULL", "{}", "enabled", "false", "NULL")),
			("eventos vacío", insert("c7", "poll", "NULL", "[]", "enabled", "false", "NULL")),
			("previo desconocido", insert("c8", "poll", "NULL", "[\"a\"]", "paused", "false", "'otro'")),
			("suspendido y enabled", insert("c9", "poll", "NULL", "[\"a\"]", "enabled", "false", "'enabled'")),
			("suspendido y disabled sin administrador", insert("c10", "poll", "NULL", "[\"a\"]", "disabled", "false", "'enabled'")),
			("marca de administrador sin disabled", insert("c11", "poll", "NULL", "[\"a\"]", "enabled", "true", "NULL")),
			("client_id con espacio", insert("con espacio", "poll", "NULL", "[\"a\"]", "enabled", "false", "NULL")),
		] {
			let error = backend.exec(&sql).await.expect_err(label);
			assert_eq!(sqlstate(&error), "23514", "{label}");
		}
		// formas válidas que las restricciones deben dejar pasar
		for (label, sql) in [
			("poll", insert("ok1", "poll", "NULL", "[\"a\"]", "paused", "false", "NULL")),
			("suspendido", insert("ok2", "push", https, "[\"a\"]", "paused", "false", "'enabled'")),
			("deshabilitado por el administrador", insert("ok3", "poll", "NULL", "[\"a\"]", "disabled", "true", "NULL")),
			("administrador durante suspensión", insert("ok4", "poll", "NULL", "[\"a\"]", "disabled", "true", "'paused'")),
		] {
			backend.exec(&sql).await.expect(label);
		}
		// updated_at no precede a created_at
		let backwards = backend
			.exec("UPDATE streams SET updated_at = created_at - interval '1 second'")
			.await
			.expect_err("no retrocede");
		assert_eq!(sqlstate(&backwards), "23514");
		// ADR-002: sin claves foráneas ni vistas compartidas
		let foreign_keys = backend
			.count(
				"SELECT count(*) FROM information_schema.table_constraints \
				 WHERE table_name = 'streams' AND constraint_type = 'FOREIGN KEY'",
			)
			.await;
		assert_eq!(foreign_keys, 0);
	},
	pending_sets_enforce_their_shape_and_unique_jti => |backend| {
		let insert = |jti: &str, client: &str, jws: &str, state: &str, resolved: &str,
			reason: &str, attempts: &str| format!(
			"INSERT INTO pending_sets (jti, client_id, event_uri, claims, jws, generated_at, \
			 state, sign_attempts, next_sign_attempt_at, resolved_at, discard_reason) \
			 VALUES ('{jti}', '{client}', 'https://e.co/x', '{{}}', {jws}, now(), '{state}', \
			 {attempts}, now(), {resolved}, {reason})"
		);
		let good = insert("j-1", "app-a", "NULL", "pending", "NULL", "NULL", "0");
		backend.exec(&good).await.unwrap();
		// el jti es único
		let duplicate = backend.exec(&good).await.expect_err("jti único");
		assert_eq!(sqlstate(&duplicate), "23505");
		for (label, sql) in [
			("estado desconocido", insert("j-2", "app-a", "NULL", "otro", "NULL", "NULL", "0")),
			("pendiente resuelto", insert("j-3", "app-a", "NULL", "pending", "now()", "NULL", "0")),
			("pendiente con motivo", insert("j-4", "app-a", "NULL", "pending", "NULL", "'emission_exhausted'", "0")),
			("entregado sin firma", insert("j-5", "app-a", "NULL", "delivered", "now()", "NULL", "0")),
			("entregado sin resolver", insert("j-6", "app-a", "'a.b.c'", "delivered", "NULL", "NULL", "0")),
			("descartado sin motivo", insert("j-7", "app-a", "NULL", "discarded", "now()", "NULL", "0")),
			("descartado sin resolver", insert("j-8", "app-a", "NULL", "discarded", "NULL", "'emission_exhausted'", "0")),
			("motivo desconocido", insert("j-9", "app-a", "NULL", "discarded", "now()", "'otro'", "0")),
			("firma vacía", insert("j-10", "app-a", "''", "pending", "NULL", "NULL", "0")),
			("intentos negativos", insert("j-11", "app-a", "NULL", "pending", "NULL", "NULL", "-1")),
			("client_id con espacio", insert("j-12", "con espacio", "NULL", "pending", "NULL", "NULL", "0")),
			("jti con espacio", insert("con espacio", "app-a", "NULL", "pending", "NULL", "NULL", "0")),
		] {
			let error = backend.exec(&sql).await.expect_err(label);
			assert_eq!(sqlstate(&error), "23514", "{label}");
		}
		for (label, sql) in [
			("firmado", insert("ok-1", "app-a", "'a.b.c'", "pending", "NULL", "NULL", "2")),
			("entregado", insert("ok-2", "app-a", "'a.b.c'", "delivered", "now()", "NULL", "0")),
			("descartado sin firma", insert("ok-3", "app-a", "NULL", "discarded", "now()", "'emission_exhausted'", "9")),
		] {
			backend.exec(&sql).await.expect(label);
		}
		// T-06: los intentos de entrega push no son negativos; sin entrega
		// programada es válido (nulo = debido al firmarse)
		let negative = backend
			.exec("UPDATE pending_sets SET delivery_attempts = -1 WHERE jti = 'ok-1'")
			.await
			.expect_err("intentos de entrega negativos");
		assert_eq!(sqlstate(&negative), "23514");
		backend
			.exec("UPDATE pending_sets SET delivery_attempts = 3, next_delivery_attempt_at = now() WHERE jti = 'ok-1'")
			.await
			.expect("entrega programada");
		// ADR-002: sin claves foráneas hacia otras tablas
		let foreign_keys = backend
			.count(
				"SELECT count(*) FROM information_schema.table_constraints \
				 WHERE table_name = 'pending_sets' AND constraint_type = 'FOREIGN KEY'",
			)
			.await;
		assert_eq!(foreign_keys, 0);
	},
	account_client_ids_enforce_their_shape_and_pair_uniqueness => |backend| {
		let insert = |sub: &str, client: &str| format!(
			"INSERT INTO account_client_ids (sub, client_id, stored_at) \
			 VALUES ('{sub}', '{client}', now())"
		);
		backend.exec(&insert(SUB_A, "app-a")).await.unwrap();
		backend.exec(&insert(SUB_A, "app-b")).await.unwrap();
		let duplicate = backend.exec(&insert(SUB_A, "app-a")).await.expect_err("par único");
		assert_eq!(sqlstate(&duplicate), "23505");
		for (label, sql) in [
			("sub no UUID", insert("no-es-uuid", "app-a")),
			("sub en mayúsculas", insert(&SUB_A.to_uppercase(), "app-a")),
			("client_id con espacio", insert(SUB_A, "con espacio")),
			("client_id vacío", insert(SUB_A, "")),
		] {
			let error = backend.exec(&sql).await.expect_err(label);
			assert_eq!(sqlstate(&error), "23514", "{label}");
		}
	},
	the_correlation_index_exists_and_the_copy_stays_immutable => |backend| {
		let indexes = backend
			.count(&format!(
				"SELECT count(*) FROM pg_indexes WHERE schemaname = '{}' \
				 AND indexname = 'central_events_correlation_idx'",
				backend.schema
			))
			.await;
		assert_eq!(indexes, 1);
		// el índice no cambia la inmutabilidad de la copia (FR-004)
		backend
			.exec(&raw_event(ID_A, "authorization", "x", ", ip", ", NULL"))
			.await
			.unwrap();
		let update = backend
			.exec("UPDATE central_events SET event_type = 'otro'")
			.await
			.expect_err("inmutable");
		assert_eq!(sqlstate(&update), "23000");
	},
}

// ---- Auditoría propia (T-07, BR-019, NFR-007) ---------------------------------

/// INSERT crudo de una fila de `audit_events`.
fn raw_audit(columns: &str, values: &str) -> String {
	format!(
		"INSERT INTO audit_events (event_type, occurred_at{columns}) \
		 VALUES ({values})"
	)
}

const AUDIT_ALERT: &str = "00000000-0000-4000-8000-0000000000a1";

pg_tests! {
	audit_events_reject_update_delete_and_truncate => |backend| {
		backend
			.exec(&raw_audit(", ip", "'ip_unblocked', now(), '203.0.113.7'"))
			.await
			.unwrap();
		for sql in [
			"UPDATE audit_events SET event_type = 'ip_blocked'",
			"UPDATE audit_events SET occurred_at = now()",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM audit_events").await, 1);
	},
	audit_events_have_no_expiry_policy_and_no_foreign_keys => |backend| {
		// NFR-007: ninguna columna de expiración ni de purga
		let expiry_columns = backend
			.count(&format!(
				"SELECT count(*) FROM information_schema.columns \
				 WHERE table_schema = '{}' AND table_name = 'audit_events' \
				 AND (column_name ILIKE '%expir%' OR column_name ILIKE '%ttl%' \
				 OR column_name ILIKE '%purge%' OR column_name ILIKE '%delete%')",
				backend.schema
			))
			.await;
		assert_eq!(expiry_columns, 0);
		let foreign_keys = backend
			.count(&format!(
				"SELECT count(*) FROM information_schema.table_constraints \
				 WHERE constraint_schema = '{}' AND table_name = 'audit_events' \
				 AND constraint_type = 'FOREIGN KEY'",
				backend.schema
			))
			.await;
		assert_eq!(foreign_keys, 0);
		// los tres triggers de inmutabilidad (UPDATE, DELETE y TRUNCATE)
		let triggers = backend
			.count(&format!(
				"SELECT count(*) FROM pg_trigger t \
				 JOIN pg_class c ON c.oid = t.tgrelid \
				 JOIN pg_namespace n ON n.oid = c.relnamespace \
				 WHERE n.nspname = '{}' AND c.relname = 'audit_events' AND NOT t.tgisinternal",
				backend.schema
			))
			.await;
		assert_eq!(triggers, 3);
	},
	audit_events_enforce_their_shape => |backend| {
		let ok = [
			("alerta", ", alert_id", format!("'alert_created', now(), '{AUDIT_ALERT}'")),
			("bloqueo con alerta", ", ip, alert_id", format!("'ip_blocked', now(), '203.0.113.7', '{AUDIT_ALERT}'")),
			("stream con actor", ", client_id, actor_kind, actor_value", "'stream_created', now(), 'app-a', 'client', 'app-a'".to_owned()),
			("SET", ", client_id, jti", "'set_delivered', now(), 'app-a', 's-1'".to_owned()),
			("consulta", ", actor_kind, actor_value", "'audit_queried', now(), 'administrator', 'admin-1'".to_owned()),
		];
		for (label, columns, values) in &ok {
			backend.exec(&raw_audit(columns, values)).await.expect(label);
		}
		let bad = [
			("tipo desconocido", ", ip", "'otro', now(), '203.0.113.7'".to_owned()),
			("alerta sin id", ", ip", "'alert_created', now(), '203.0.113.7'".to_owned()),
			("alerta con IP ajena", ", alert_id, ip", format!("'alert_created', now(), '{AUDIT_ALERT}', '203.0.113.7'")),
			("alerta con id mal formado", ", alert_id", "'alert_created', now(), 'no-es-uuid'".to_owned()),
			("desbloqueo con alerta", ", ip, alert_id", format!("'ip_unblocked', now(), '203.0.113.7', '{AUDIT_ALERT}'")),
			("bloqueo sin IP", ", alert_id", format!("'ip_blocked', now(), '{AUDIT_ALERT}'")),
			("stream sin client_id", ", ip", "'stream_created', now(), '203.0.113.7'".to_owned()),
			("stream con jti", ", client_id, jti", "'stream_created', now(), 'app-a', 's-1'".to_owned()),
			("SET sin jti", ", client_id", "'set_delivered', now(), 'app-a'".to_owned()),
			("client_id con espacios", ", client_id", "'stream_created', now(), 'a b'".to_owned()),
			("jti vacío", ", client_id, jti", "'set_delivered', now(), 'app-a', ''".to_owned()),
			("consulta sin actor", "", "'audit_queried', now()".to_owned()),
			("consulta con actor cliente", ", actor_kind, actor_value", "'audit_queried', now(), 'client', 'app-a'".to_owned()),
			("consulta con identificadores", ", ip, actor_kind, actor_value", "'audit_queried', now(), '203.0.113.7', 'administrator', 'a'".to_owned()),
			("clase de actor desconocida", ", client_id, actor_kind, actor_value", "'stream_created', now(), 'app-a', 'sistema', 'x'".to_owned()),
			("actor sin valor", ", client_id, actor_kind", "'stream_created', now(), 'app-a', 'client'".to_owned()),
			("valor de actor sin clase", ", client_id, actor_value", "'stream_created', now(), 'app-a', 'x'".to_owned()),
			("actor con caracteres de control", ", client_id, actor_kind, actor_value", "'stream_created', now(), 'app-a', 'context', E'a\\nb'".to_owned()),
		];
		for (label, columns, values) in &bad {
			let error = backend
				.exec(&raw_audit(columns, values))
				.await
				.expect_err(label);
			assert_eq!(sqlstate(&error), "23514", "{label}");
		}
		assert_eq!(
			backend.count("SELECT count(*) FROM audit_events").await,
			i64::try_from(ok.len()).unwrap()
		);
	},
}
