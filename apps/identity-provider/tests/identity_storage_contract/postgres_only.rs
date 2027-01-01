//! Pruebas que solo tienen sentido contra PostgreSQL real: el esquema
//! `idp_identity_and_accounts`, su historial de migraciones propio y que no
//! se crea nada en `public` (ADR-002). Se omiten sin `TEST_DATABASE_URL`.

use identity_provider::identity_and_accounts::infrastructure::postgres::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_in_schema, migrate, migration_count,
};
use sea_orm::{ConnectionTrait, Database};

use super::backends::{PgBackend, sqlstate, test_database_url};

const CHECK: &str = "23514";
const UNIQUE: &str = "23505";
const SUB_A: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const SUB_B: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a11";
const SUB_C: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a12";

/// `INSERT` de una cuenta con los datos mínimos válidos; cada prueba cambia
/// solo lo que quiere romper.
fn insert_account(
	sub: &str,
	state: &str,
	email: &str,
	verified: bool,
	alias: Option<&str>,
	alias_key: Option<&str>,
) -> String {
	let quote = |value: Option<&str>| value.map_or("NULL".to_owned(), |v| format!("'{v}'"));
	format!(
		"INSERT INTO accounts (sub, state, origin, email, email_verified, admin_role, given_name, \
		 family_name, birth_date, alias, alias_key, password_hash, terms_version, terms_accepted_at, created_at, \
		 updated_at) VALUES ('{sub}', '{state}', 'self_registration', '{email}', {verified}, false, 'Ana', \
		 'Gómez', '1990-01-01', {}, {}, '$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA', '2026-12', \
		 now(), now(), now())",
		quote(alias),
		quote(alias_key)
	)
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

fn tables_in(schema: &str) -> String {
	format!("SELECT count(*) FROM pg_tables WHERE schemaname = '{schema}'")
}

const AUDIT_INSERT: &str = "INSERT INTO audit_events (event_type, subject, actor_kind, actor_value, \
	 ip, user_agent, occurred_at, source_event_id) VALUES";
const INTEGRITY: &str = "23000";

pg_tests! {
	// NFR-013, BR-025: la auditoría es inmutable y permanente; sin clave
	// foránea hacia `accounts`
	the_audit_table_is_immutable_and_survives_its_account => |backend| {
		backend.exec(&insert_account(SUB_A, "pending", "ana@yimall.co", false, None, None)).await.expect("cuenta");
		backend.exec(&format!("{AUDIT_INSERT} ('account_registered', '{SUB_A}', 'account', '{SUB_A}', '203.0.113.7', 'agente', now(), NULL)")).await.expect("evento");
		for (what, sql) in [
			("UPDATE", "UPDATE audit_events SET ip = '10.0.0.1'"),
			("DELETE", "DELETE FROM audit_events"),
			("TRUNCATE", "TRUNCATE audit_events"),
		] {
			let error = backend.exec(sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), INTEGRITY, "{what}: {error}");
		}
		// Borrar la cuenta no toca su rastro.
		backend.exec(&format!("DELETE FROM accounts WHERE sub = '{SUB_A}'")).await.expect("borrar cuenta");
		assert_eq!(backend.count("SELECT count(*) FROM audit_events").await, 1);
	},

	// La tabla de auditoría rechaza lo que el dominio nunca guarda
	the_audit_table_rejects_rows_the_domain_never_writes => |backend| {
		let row = |kind: &str, subject: &str, actor: &str, value: &str, agent: &str, source: &str| {
			format!("{AUDIT_INSERT} ('{kind}', {subject}, '{actor}', {value}, NULL, {agent}, now(), {source})")
		};
		let sub = format!("'{SUB_A}'");
		let ok = row("totp_verified", &sub, "context", "'authentication'", "NULL", "NULL");
		backend.exec(&ok).await.expect("fila válida");
		let uuid = "'9b0f3c4e-6d7a-4f1c-8a2b-5c4d3e2f1a00'";
		for (what, sql, code) in [
			("tipo desconocido", row("otro", &sub, "context", "'authentication'", "NULL", "NULL"), CHECK),
			("sin sub (no es la consulta del admin)", row("totp_verified", "NULL", "context", "'authentication'", "NULL", "NULL"), CHECK),
			("sub que no es UUID", row("totp_verified", "'no-es-uuid'", "context", "'authentication'", "NULL", "NULL"), CHECK),
			("actor desconocido", row("totp_verified", &sub, "robot", "'x'", "NULL", "NULL"), CHECK),
			("actor sistema con valor", row("totp_verified", &sub, "system", "'x'", "NULL", "NULL"), CHECK),
			("actor cuenta sin valor", row("totp_verified", &sub, "account", "NULL", "NULL", "NULL"), CHECK),
			("navegador con control", row("totp_verified", &sub, "context", "'a'", "E'mal\\x07'", "NULL"), CHECK),
			("navegador de 257 caracteres", row("totp_verified", &sub, "context", "'a'", &format!("'{}'", "x".repeat(257)), "NULL"), CHECK),
			("consulta de auditoría por un contexto", row("audit_queried", "NULL", "context", "'a'", "NULL", "NULL"), CHECK),
			("consulta de auditoría publicada", row("audit_queried", "NULL", "administrator", "'a'", "NULL", uuid), CHECK),
			("origen que no es UUID", row("totp_verified", &sub, "context", "'a'", "NULL", "'abc'"), CHECK),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), code, "{what}: {error}");
		}
		let with_source = row("totp_verified", &sub, "context", "'a'", "NULL", uuid);
		backend.exec(&with_source).await.expect("primer origen");
		let error = backend.exec(&with_source).await.expect_err("origen repetido");
		assert_eq!(sqlstate(&error), UNIQUE);
		// La consulta del administrador sin `sub` sí es válida.
		backend.exec(&row("audit_queried", "NULL", "administrator", "'a'", "NULL", "NULL")).await.expect("consulta del admin");
	},

	// ADR-002: la tabla de historial es propia del esquema del contexto
	the_migration_history_lives_in_the_context_schema => |backend| {
		let rows = backend
			.count(&format!(
				"SELECT count(*) FROM \"{}\".seaql_migrations",
				backend.schema
			))
			.await;
		assert_eq!(rows, i64::try_from(migration_count()).unwrap());
		let tables = backend.count(&tables_in(&backend.schema)).await;
		assert_eq!(
			tables, 13,
			"seaql_migrations, las cuatro tablas de T-02, las dos de T-04, las tres del outbox, audit_events de T-05, erased_accounts y email_changes"
		);
		for table in [
			"accounts",
			"registration_verifications",
			"verification_sends",
			"registration_attempts",
			"second_factors",
			"backup_codes",
			"outbox",
			"outbox_confirmations",
			"outbox_failed_events",
			"audit_events",
			"erased_accounts",
			"email_changes",
		] {
			let found = backend
				.count(&format!(
					"SELECT count(*) FROM pg_tables WHERE schemaname = '{}' AND tablename = '{table}'",
					backend.schema
				))
				.await;
			assert_eq!(found, 1, "{table}");
		}
	},

	// ADR-002: ninguna clave foránea sale del esquema del contexto
	no_foreign_key_leaves_the_context_schema => |backend| {
		let leaving = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c \
				 JOIN pg_class a ON a.oid = c.conrelid JOIN pg_class b ON b.oid = c.confrelid \
				 WHERE c.contype = 'f' AND a.relnamespace = '{0}'::regnamespace \
				 AND b.relnamespace <> a.relnamespace",
				backend.schema
			))
			.await;
		assert_eq!(leaving, 0);
		let internal = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c JOIN pg_class a ON a.oid = c.conrelid \
				 WHERE c.contype = 'f' AND a.relnamespace = '{0}'::regnamespace",
				backend.schema
			))
			.await;
		assert_eq!(
			internal, 5,
			"verificación, cambio de correo, factores y códigos de respaldo -> cuenta, y confirmaciones -> outbox, dentro del esquema"
		);
	},

	// Las restricciones de `accounts` rechazan lo que el dominio nunca guarda
	the_accounts_table_rejects_rows_the_domain_never_writes => |backend| {
		let base = |sub: &str, state: &str, email: &str, verified: bool, alias: Option<&str>| {
			insert_account(sub, state, email, verified, alias, alias.map(str::to_lowercase).as_deref())
		};
		backend.exec(&base(SUB_A, "pending", "ana@yimall.co", false, Some("Ana"))).await.expect("fila válida");
		for (what, sql, expected) in [
			("sub que no es v4", base("00000000-0000-1000-8000-000000000000", "pending", "b@yimall.co", false, None), CHECK),
			("estado desconocido", base(SUB_B, "otro", "b@yimall.co", false, None), CHECK),
			("correo en mayúsculas", base(SUB_B, "pending", "B@yimall.co", false, None), CHECK),
			("pendiente ya verificada", base(SUB_B, "pending", "b@yimall.co", true, None), CHECK),
			("activa sin verificar", base(SUB_B, "active", "b@yimall.co", false, None), CHECK),
			("alias sin clave", insert_account(SUB_B, "pending", "b@yimall.co", false, Some("Zeta"), None), CHECK),
			("clave que no es el alias en minúsculas", insert_account(SUB_B, "pending", "b@yimall.co", false, Some("Zeta"), Some("ZETA")), CHECK),
			("correo repetido", base(SUB_B, "pending", "ana@yimall.co", false, None), UNIQUE),
			("alias repetido sin distinguir mayúsculas", base(SUB_B, "pending", "b@yimall.co", false, Some("ANA")), UNIQUE),
			("sub repetido", base(SUB_A, "pending", "b@yimall.co", false, None), UNIQUE),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		// una cuenta borrada libera el alias
		backend.exec(&base(SUB_B, "deleted", "b@yimall.co", false, Some("Zeta"))).await.expect("borrada");
		backend.exec(&base(SUB_C, "pending", "c@yimall.co", false, Some("zeta"))).await.expect("alias libre");
		let without_hash = "INSERT INTO accounts (sub, state, origin, email, email_verified, admin_role, \
			given_name, family_name, birth_date, password_hash, terms_version, terms_accepted_at, created_at, updated_at) \
			VALUES ('7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a14', 'pending', 'self_registration', 'd@yimall.co', \
			false, false, 'A', 'B', '1990-01-01', NULL, 'v', now(), now(), now())";
		assert_eq!(sqlstate(&backend.exec(without_hash).await.expect_err("sin hash")), "23502");
	},

	// US-017 FR-103: una cuenta pendiente nunca tiene el rol; el rol es
	// obligatorio y se conserva al desactivar (FR-104)
	the_admin_role_is_mandatory_and_never_belongs_to_a_pending_account => |backend| {
		let with_role = |sub: &str, state: &str, email: &str, role: &str| {
			insert_account(sub, state, email, state == "active", None, None)
				.replacen("false, 'Ana'", &format!("{role}, 'Ana'"), 1)
		};
		assert_eq!(
			sqlstate(
				&backend
					.exec(&with_role(SUB_A, "pending", "a@yimall.co", "true"))
					.await
					.expect_err("pendiente con rol")
			),
			"23514"
		);
		assert_eq!(
			sqlstate(
				&backend
					.exec(&with_role(SUB_A, "pending", "a@yimall.co", "NULL"))
					.await
					.expect_err("rol nulo")
			),
			"23502"
		);
		backend.exec(&with_role(SUB_B, "active", "b@yimall.co", "true")).await.expect("activa con rol");
		backend
			.exec(&format!("UPDATE accounts SET state = 'deactivated', email_verified = true WHERE sub = '{SUB_B}'"))
			.await
			.expect("desactivada conserva el rol");
		assert_eq!(
			backend.count("SELECT count(*) FROM accounts WHERE admin_role").await,
			1
		);
	},

	// Las restricciones de verificaciones y contadores
	the_verification_and_counter_tables_reject_malformed_rows => |backend| {
		backend.exec(&insert_account(SUB_A, "pending", "ana@yimall.co", false, None, None)).await.expect("cuenta");
		let token = "a".repeat(64);
		let verification = |account: &str, hash: &str, token: &str, failed: i32| {
			format!(
				"INSERT INTO registration_verifications (account_id, email, code_hash, \
				 browser_token_hash, issued_at, expires_at, failed_attempts) VALUES \
				 ('{account}', 'ana@yimall.co', '{hash}', '{token}', now(), now() + interval '10 minutes', {failed})"
			)
		};
		let argon = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";
		backend.exec(&verification(SUB_A, argon, &token, 0)).await.expect("válida");
		for (what, sql, expected) in [
			("cuenta inexistente", verification(SUB_B, argon, &"b".repeat(64), 0), "23503"),
			("hash de código que no es argon2id", verification(SUB_A, "texto", &token, 0), CHECK),
			("token con forma inválida", verification(SUB_A, argon, "XYZ", 0), CHECK),
			("fallos negativos", verification(SUB_A, argon, &token, -1), CHECK),
			("una segunda verificación para la misma cuenta", verification(SUB_A, argon, &"c".repeat(64), 0), UNIQUE),
			("correo de envío en mayúsculas", "INSERT INTO verification_sends (email, sent_at) VALUES ('A@Yimall.co', now())".to_owned(), CHECK),
			("IP vacía", "INSERT INTO registration_attempts (ip, attempted_at) VALUES ('', now())".to_owned(), CHECK),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
	},


	// US-012 / NFR-006: las tablas de factores rechazan lo que el dominio nunca
	// guarda y se borran con su cuenta
	the_factor_tables_reject_malformed_rows_and_cascade => |backend| {
		backend.exec(&insert_account(SUB_A, "active", "ana@yimall.co", true, None, None)).await.expect("cuenta");
		let secret = "\\x".to_owned() + &"ab".repeat(45);
		let factor = |account: &str, kind: &str, status: &str, secret: &str, step: &str, confirmed: &str| {
			format!(
				"INSERT INTO second_factors (account_id, kind, status, secret_encrypted, last_accepted_step, \
				 created_at, confirmed_at) VALUES ('{account}', '{kind}', '{status}', {secret}, {step}, now(), {confirmed})"
			)
		};
		let sealed = format!("'{secret}'::bytea");
		let valid = factor(SUB_A, "totp", "active", &sealed, "7", "now()");
		backend.exec(&valid).await.expect("TOTP activo válido");
		backend.exec(&factor(SUB_A, "email", "active", "NULL", "NULL", "now()")).await.expect("correo válido");
		for (what, sql, expected) in [
			("el mismo tipo dos veces", valid.clone(), UNIQUE),
			("cuenta inexistente", factor(SUB_B, "totp", "pending", &sealed, "NULL", "NULL"), "23503"),
			("tipo desconocido", factor(SUB_A, "sms", "pending", "NULL", "NULL", "NULL"), CHECK),
			("estado desconocido", factor(SUB_A, "totp", "closed", &sealed, "NULL", "NULL"), CHECK),
			("TOTP sin secreto", factor(SUB_A, "totp", "pending", "NULL", "NULL", "NULL"), CHECK),
			("TOTP con secreto demasiado corto", factor(SUB_A, "totp", "pending", "'\\x0102'::bytea", "NULL", "NULL"), CHECK),
			("correo con secreto", factor(SUB_A, "email", "pending", &sealed, "NULL", "NULL"), CHECK),
			("pendiente con paso aceptado", factor(SUB_A, "totp", "pending", &sealed, "3", "NULL"), CHECK),
			("pendiente ya confirmado", factor(SUB_A, "totp", "pending", &sealed, "NULL", "now()"), CHECK),
			("activo sin confirmación", factor(SUB_A, "totp", "active", &sealed, "3", "NULL"), CHECK),
			("paso negativo", factor(SUB_A, "totp", "active", &sealed, "-1", "now()"), CHECK),
		] {
			// Cada intento válido en otra cuenta o tipo choca por su regla.
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		let code = |account: &str, slot: i32, hash: &str, used: &str| {
			format!(
				"INSERT INTO backup_codes (account_id, slot, code_hash, issued_at, used_at) \
				 VALUES ('{account}', {slot}, '{hash}', now(), {used})"
			)
		};
		let argon = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";
		backend.exec(&code(SUB_A, 0, argon, "NULL")).await.expect("código válido");
		backend.exec(&code(SUB_A, 9, argon, "now()")).await.expect("código usado válido");
		for (what, sql, expected) in [
			("la misma posición", code(SUB_A, 0, argon, "NULL"), UNIQUE),
			("posición 10", code(SUB_A, 10, argon, "NULL"), CHECK),
			("posición negativa", code(SUB_A, -1, argon, "NULL"), CHECK),
			("hash que no es argon2id", code(SUB_A, 1, "123456", "NULL"), CHECK),
			("cuenta inexistente", code(SUB_B, 1, argon, "NULL"), "23503"),
			("uso anterior a la emisión", code(SUB_A, 2, argon, "now() - interval '1 day'"), CHECK),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		// Borrar la cuenta borra sus factores y códigos (en cascada).
		backend.exec(&format!("DELETE FROM accounts WHERE sub = '{SUB_A}'")).await.expect("borrar");
		assert_eq!(backend.count("SELECT count(*) FROM second_factors").await, 0);
		assert_eq!(backend.count("SELECT count(*) FROM backup_codes").await, 0);
	},

	// Migrar de nuevo no cambia nada (idempotente)
	migrating_twice_changes_nothing => |backend| {
		migrate(&backend.pool).await.expect("segunda migración");
		let rows = backend
			.count(&format!("SELECT count(*) FROM \"{}\".seaql_migrations", backend.schema))
			.await;
		assert_eq!(rows, i64::try_from(migration_count()).unwrap());
	},

	// Dos arranques simultáneos no se pisan (candado consultivo)
	concurrent_migrations_serialize => |backend| {
		let (a, b) = tokio::join!(migrate(&backend.pool), migrate(&backend.pool));
		a.expect("primera");
		b.expect("segunda");
	},

	// ADR-002: la conexión fija el `search_path` al esquema del contexto
	the_connection_search_path_is_the_context_schema => |backend| {
		let row = backend.one("SELECT current_schema()").await;
		let current: String = row.try_get_by_index(0).expect("texto");
		assert_eq!(current, backend.schema);
	},
}

// ADR-002: migrar no crea nada en `public`
#[tokio::test(flavor = "multi_thread")]
async fn migrating_creates_nothing_in_public() {
	let Some(url) = test_database_url("migrating_creates_nothing_in_public") else {
		return;
	};
	let backend = PgBackend::create_unmigrated(&url).await;
	let before = public_objects(&url).await;
	migrate(&backend.pool).await.expect("migraciones");
	assert_eq!(public_objects(&url).await, before);
}

/// Tablas, vistas, secuencias y funciones del esquema `public`.
async fn public_objects(url: &str) -> i64 {
	let admin = Database::connect(url).await.expect("conexión");
	let row = admin
		.query_one_raw(sea_orm::Statement::from_string(
			sea_orm::DbBackend::Postgres,
			"SELECT (SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
			 WHERE n.nspname = 'public') + (SELECT count(*) FROM pg_proc p JOIN pg_namespace n \
			 ON n.oid = p.pronamespace WHERE n.nspname = 'public')",
		))
		.await
		.expect("consulta")
		.expect("una fila");
	row.try_get_by_index::<i64>(0).expect("entero")
}

// El esquema por omisión es el de ADR-002 y `public` se rechaza
#[tokio::test(flavor = "multi_thread")]
async fn the_default_schema_is_the_adr002_one_and_public_is_refused() {
	assert_eq!(SCHEMA, "idp_identity_and_accounts");
	let Some(url) = test_database_url("the_default_schema_is_the_adr002_one_and_public_is_refused")
	else {
		return;
	};
	let error = connect_pool_in_schema(&url, "public", PoolSettings::default())
		.await
		.err()
		.expect("public no es válido");
	assert!(matches!(error, StorageInitError::InvalidSchema));
}
