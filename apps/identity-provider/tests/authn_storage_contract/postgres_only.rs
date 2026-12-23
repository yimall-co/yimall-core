//! Tests that only make sense against a real PostgreSQL: the
//! `idp_authentication` schema, its own migration history, the table
//! constraints, that only hashes are stored and that nothing is created in
//! `public` (ADR-002). Skipped without `TEST_DATABASE_URL`.

use identity_provider::authentication::domain::{
	Acr, NewSession, RequestContext, Session, SessionCookie, SessionId, SessionSlot,
};
use identity_provider::authentication::infrastructure::postgres::{
	PoolSettings, SCHEMA, StorageInitError, connect_pool_in_schema, migrate, migration_count,
};
use sea_orm::{ConnectionTrait, Database};

use super::backends::{PgBackend, sqlstate, test_database_url};
use super::contract::{at, sub};

const CHECK: &str = "23514";
const UNIQUE: &str = "23505";
const NOT_NULL: &str = "23502";

const SUB_A: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const SUB_B: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a11";

fn hash(c: char) -> String {
	c.to_string().repeat(64)
}

fn sid(c: char) -> String {
	c.to_string().repeat(43)
}

/// `INSERT` of a session in slot 0 with minimal valid data; each test changes
/// only what it wants to break.
#[allow(clippy::too_many_arguments)]
fn insert_session(
	sid: &str,
	cookie: &str,
	sub: &str,
	acr: &str,
	amr: &str,
	browser: &str,
	extra: (&str, &str),
) -> String {
	insert_session_in_slot("0", sid, cookie, sub, acr, amr, browser, extra)
}

/// Like [`insert_session`] with the SQL literal of the slot.
#[allow(clippy::too_many_arguments)]
fn insert_session_in_slot(
	slot: &str,
	sid: &str,
	cookie: &str,
	sub: &str,
	acr: &str,
	amr: &str,
	browser: &str,
	extra: (&str, &str),
) -> String {
	let (columns, values) = extra;
	format!(
		"INSERT INTO sessions (sid, cookie_hash, sub, acr, amr, browser_id_hash, slot, remember, \
		 auth_time, created_at, last_seen_at, expires_at{columns}) VALUES ('{sid}', '{cookie}', '{sub}', \
		 '{acr}', '{amr}', '{browser}', {slot}, false, now(), now(), now(), now() + interval '30 minutes'{values})"
	)
}

fn valid(sid_c: char, cookie_c: char, sub: &str, browser_c: char) -> String {
	insert_session(
		&sid(sid_c),
		&hash(cookie_c),
		sub,
		"pwd",
		"pwd",
		&hash(browser_c),
		("", ""),
	)
}

const UUID_A: &str = "0b1c2d3e-4f50-4a61-8b72-93a4b5c6d7e8";

/// `INSERT` of an audit row with the given SQL literals (`sub`, `sid`,
/// `cause`) and, if any, the outbox id.
fn audit_row(kind: &str, sub: &str, sid: &str, cause: &str, source: Option<&str>) -> String {
	let source = source.map_or("NULL".to_owned(), |id| format!("'{id}'"));
	format!(
		"INSERT INTO audit_events (event_type, subject, sid, cause, occurred_at, source_event_id) \
		 VALUES ('{kind}', {sub}, {sid}, {cause}, now(), {source})"
	)
}

/// A row without sub, sid or cause with one extra column set.
fn audit_row_with(kind: &str, column: &str, value: &str, source: Option<&str>) -> String {
	let source = source.map_or("NULL".to_owned(), |id| format!("'{id}'"));
	format!(
		"INSERT INTO audit_events (event_type, {column}, occurred_at, source_event_id) \
		 VALUES ('{kind}', {value}, now(), {source})"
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

pg_tests! {
	// ADR-002: the history table is own to the context schema
	the_migration_history_lives_in_the_context_schema => |backend| {
		let rows = backend
			.count(&format!("SELECT count(*) FROM \"{}\".seaql_migrations", backend.schema))
			.await;
		assert_eq!(rows, i64::try_from(migration_count()).unwrap());
		assert_eq!(
			backend.count(&tables_in(&backend.schema)).await,
			13,
			"seaql_migrations, sessions, known_browsers, login_failures, login_blocks, pending_logins, email_codes, email_code_sends, password_recoveries, outbox, outbox_confirmations, outbox_failed_events and audit_events"
		);
		for table in [
			"sessions",
			"known_browsers",
			"login_failures",
			"login_blocks",
			"pending_logins",
			"email_codes",
			"email_code_sends",
			"password_recoveries",
			"outbox",
			"outbox_confirmations",
			"outbox_failed_events",
			"audit_events",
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

	// ADR-002: no foreign key at all (the sub belongs to another context)
	no_foreign_key_leaves_the_context_schema => |backend| {
		// ADR-002: none towards another schema. The only one inside is the
		// confirmations of the outbox pointing to their event.
		let crossing = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c JOIN pg_class a ON a.oid = c.conrelid \
				 JOIN pg_class b ON b.oid = c.confrelid \
				 WHERE c.contype = 'f' AND a.relnamespace = '{0}'::regnamespace \
				 AND b.relnamespace <> a.relnamespace",
				backend.schema
			))
			.await;
		assert_eq!(crossing, 0);
		let inside = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c JOIN pg_class a ON a.oid = c.conrelid \
				 WHERE c.contype = 'f' AND a.relnamespace = '{0}'::regnamespace",
				backend.schema
			))
			.await;
		assert_eq!(inside, 1);
	},

	// NFR-005, NFR-007: only hashes are stored, never the cookie value nor the browser id
	only_the_hashes_of_the_cookie_and_the_browser_id_are_stored => |backend| {
		let stores = backend.stores();
		let cookie = SessionCookie::generate().unwrap();
		let browser_id = identity_provider::authentication::domain::BrowserId::generate().unwrap();
		let session = Session::create(
			NewSession {
				sid: SessionId::generate().unwrap(),
				cookie_hash: cookie.hash(),
				sub: sub(1),
				acr: Acr::Pwd,
				browser: browser_id.hash(),
				slot: SessionSlot::new(0).unwrap(),
				remember: false,
				context: RequestContext::none(),
			},
			at(0),
		);
		let mut tx = stores.uow.begin().await.unwrap();
		tx.sessions().save(&session).await.unwrap();
		tx.commit().await.unwrap();
		let stored = backend
			.count(&format!(
				"SELECT count(*) FROM sessions WHERE cookie_hash = '{}' AND browser_id_hash = '{}' \
				 AND sid <> '{}' AND sid <> cookie_hash",
				cookie.hash().as_str(),
				browser_id.hash().as_str(),
				cookie.expose()
			))
			.await;
		assert_eq!(stored, 1);
		let leaked = backend
			.count(&format!(
				"SELECT count(*) FROM sessions s WHERE s::text LIKE '%{}%' OR s::text LIKE '%{}%'",
				cookie.expose(),
				browser_id.expose()
			))
			.await;
		assert_eq!(leaked, 0, "no column carries the raw values");
	},

	// The sessions constraints reject what the domain never writes
	the_sessions_table_rejects_rows_the_domain_never_writes => |backend| {
		backend.exec(&valid('a', 'b', SUB_A, 'c')).await.expect("valid row");
		let with = |cols: &str, vals: &str| {
			insert_session(&sid('d'), &hash('e'), SUB_B, "pwd", "pwd", &hash('f'), (cols, vals))
		};
		let bad_sub = insert_session(&sid('d'), &hash('e'), "7d4f0c1e-3b52-1a0e-9a53-0c4b1f5f2a11", "pwd", "pwd", &hash('f'), ("", ""));
		let bad_cookie = insert_session(&sid('d'), "XYZ", SUB_B, "pwd", "pwd", &hash('f'), ("", ""));
		let bad_sid = insert_session("short", &hash('e'), SUB_B, "pwd", "pwd", &hash('f'), ("", ""));
		let bad_browser = insert_session(&sid('d'), &hash('e'), SUB_B, "pwd", "pwd", "nope", ("", ""));
		let bad_acr = insert_session(&sid('d'), &hash('e'), SUB_B, "aal2", "pwd", &hash('f'), ("", ""));
		let amr_mismatch = insert_session(&sid('d'), &hash('e'), SUB_B, "pwd", "pwd,otp,mfa", &hash('f'), ("", ""));
		let mfa_mismatch = insert_session(&sid('d'), &hash('e'), SUB_B, "mfa", "pwd", &hash('f'), ("", ""));
		for (what, sql, expected) in [
			("sub that is not v4", bad_sub, CHECK),
			("cookie hash with a wrong shape", bad_cookie, CHECK),
			("sid with a wrong shape", bad_sid, CHECK),
			("browser hash with a wrong shape", bad_browser, CHECK),
			("unknown acr", bad_acr, CHECK),
			("pwd with the mfa amr", amr_mismatch, CHECK),
			("mfa with the pwd amr", mfa_mismatch, CHECK),
			("closed without a cause", with(", closed_at", ", now()"), CHECK),
			("a cause without being closed", with(", close_cause", ", 'logout'"), CHECK),
			("unknown cause", with(", closed_at, close_cause", ", now(), 'other'"), CHECK),
			("closed before creation", with(", closed_at, close_cause", ", now() - interval '1 day', 'logout'"), CHECK),
			("last use before creation", with("", "").replace("now(), now(), now() + interval", "now(), now() - interval '1 hour', now() + interval"), CHECK),
			("user agent with a control character", with(", user_agent", ", E'bad\\x07'"), CHECK),
			("empty user agent", with(", user_agent", ", ''"), CHECK),
			("user agent of 257 characters", with(", user_agent", &format!(", '{}'", "x".repeat(257))), CHECK),
			("empty ip", with(", ip", ", ''"), CHECK),
			("repeated sid", insert_session(&sid('a'), &hash('e'), SUB_B, "pwd", "pwd", &hash('f'), ("", "")), UNIQUE),
			("repeated cookie hash", insert_session(&sid('d'), &hash('b'), SUB_B, "pwd", "pwd", &hash('f'), ("", "")), UNIQUE),
			("second open session of the account in the browser", insert_session(&sid('d'), &hash('e'), SUB_A, "pwd", "pwd", &hash('c'), ("", "")), UNIQUE),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		// a required column cannot be null
		let null_hash = valid('d', 'e', SUB_B, 'f').replacen(&format!("'{}'", hash('e')), "NULL", 1);
		assert_eq!(sqlstate(&backend.exec(&null_hash).await.expect_err("null cookie hash")), NOT_NULL);
		// closing frees the slot: a closed row does not collide
		backend
			.exec("UPDATE sessions SET closed_at = now(), close_cause = 'logout'")
			.await
			.expect("close");
		backend
			.exec(&insert_session(&sid('d'), &hash('e'), SUB_A, "pwd", "pwd", &hash('c'), ("", "")))
			.await
			.expect("the slot is free again");
	},

	// BR-007, decision 12: the slot is always 0..=4 and one open session holds it
	the_sessions_table_enforces_the_slots_of_a_browser => |backend| {
		// each session is of another account: only the slot may clash
		let in_slot = |slot: &str, n: char, browser: char| {
			let account = sub(n.to_digit(16).unwrap().try_into().unwrap());
			insert_session_in_slot(
				slot, &sid(n), &hash(n), account.as_str(), "pwd", "pwd", &hash(browser), ("", ""),
			)
		};
		backend.exec(&in_slot("2", 'a', 'f')).await.expect("a valid slot");
		// each slot of the range works, the same slot of another browser too
		for (slot, n) in [("0", 'b'), ("4", 'c')] {
			backend.exec(&in_slot(slot, n, 'e')).await.expect(slot);
		}
		backend.exec(&in_slot("2", 'd', 'e')).await.expect("the same slot of another browser");
		for (what, sql, expected) in [
			("slot 5", in_slot("5", '1', 'g'), CHECK),
			("a negative slot", in_slot("-1", '2', 'g'), CHECK),
			("a second open session in the slot of the browser", in_slot("2", '3', 'f'), UNIQUE),
			("without a slot", in_slot("NULL", '4', 'g'), NOT_NULL),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		// closing frees the slot
		backend
			.exec(&format!(
				"UPDATE sessions SET closed_at = now(), close_cause = 'logout' WHERE sid = '{}'",
				sid('a')
			))
			.await
			.expect("close");
		backend.exec(&in_slot("2", '5', 'f')).await.expect("the slot is free again");
		// the unique index only concerns open sessions
		assert_eq!(
			backend
				.count(&format!(
					// Catalog flags only: `pg_indexes.indexdef` would call
					// `pg_get_indexdef` on indexes of schemas that parallel tests
					// are dropping (relation_open race).
					"SELECT count(*) FROM pg_index i \
					 JOIN pg_class c ON c.oid = i.indexrelid \
					 WHERE c.relnamespace = '{}'::regnamespace \
					 AND c.relname = 'sessions_open_browser_slot_key' \
					 AND i.indisunique AND i.indpred IS NOT NULL",
					backend.schema
				))
				.await,
			1
		);
	},

	// The known-browsers constraints
	the_known_browsers_table_rejects_malformed_rows => |backend| {
		let row = |sub: &str, browser: &str| {
			format!(
				"INSERT INTO known_browsers (sub, browser_id_hash, last_authenticated_at) \
				 VALUES ('{sub}', '{browser}', now())"
			)
		};
		backend.exec(&row(SUB_A, &hash('a'))).await.expect("valid row");
		for (what, sql, expected) in [
			("sub that is not v4", row("nope", &hash('a')), CHECK),
			("browser hash with a wrong shape", row(SUB_A, "nope"), CHECK),
			("the same pair twice", row(SUB_A, &hash('a')), UNIQUE),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		backend.exec(&row(SUB_B, &hash('a'))).await.expect("another account, same browser");
	},

	// The lockout tables reject what the domain never writes (US-010)
	the_lockout_tables_reject_malformed_rows => |backend| {
		let failure = |identifier: &str, ip: &str| {
			format!(
				"INSERT INTO login_failures (identifier_hash, ip, failed_at) \
				 VALUES ('{identifier}', '{ip}', now())"
			)
		};
		let block = |identifier: &str, ip: &str| {
			format!(
				"INSERT INTO login_blocks (identifier_hash, ip, blocked_until) \
				 VALUES ('{identifier}', '{ip}', now() + interval '5 minutes')"
			)
		};
		backend.exec(&failure(&hash('a'), "203.0.113.5")).await.expect("valid failure");
		backend.exec(&failure(&hash('a'), "203.0.113.5")).await.expect("failures repeat");
		backend.exec(&block(&hash('a'), "203.0.113.5")).await.expect("valid block");
		for (what, sql, expected) in [
			("clear identifier in a failure", failure("ana@yimall.co", "203.0.113.5"), CHECK),
			("empty ip in a failure", failure(&hash('a'), ""), CHECK),
			("clear identifier in a block", block("ana@yimall.co", "203.0.113.5"), CHECK),
			("the same pair blocked twice", block(&hash('a'), "203.0.113.5"), UNIQUE),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
		backend.exec(&block(&hash('a'), "198.51.100.7")).await.expect("another IP");
	},

	// FR-092: a step-up pending login is a second-factor one without a session
	// to close
	step_up_pending_logins_keep_their_shape => |backend| {
		let sid = "A".repeat(43);
		let pending = |handle: &str, step: &str, close: &str, step_up: &str| {
			format!(
				"INSERT INTO pending_logins (handle_hash, request_id, sub, identifier_hash, \
				 browser_id_hash, remember, close_sid, step, step_up_sid, created_at) \
				 VALUES ('{handle}', 'req-1', '7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01', '{}', '{}', \
				 false, {close}, '{step}', {step_up}, now())",
				hash('b'),
				hash('c')
			)
		};
		backend
			.exec(&pending(&hash('a'), "second_factor", "NULL", &format!("'{sid}'")))
			.await
			.expect("a step-up pending login");
		for (what, sql) in [
			(
				"a step-up of an enrollment",
				pending(&hash('d'), "enrollment", "NULL", &format!("'{sid}'")),
			),
			(
				"a step-up that closes a session",
				pending(&hash('e'), "second_factor", &format!("'{sid}'"), &format!("'{sid}'")),
			),
			(
				"a malformed step-up sid",
				pending(&hash('f'), "second_factor", "NULL", "'x'"),
			),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), CHECK, "{what}");
		}
	},

	// US-009: the recovery table rejects what the domain never writes
	the_recovery_table_rejects_malformed_rows => |backend| {
		let insert = |handle: &str, request: &str, stage: &str, verified: bool| {
			format!(
				"INSERT INTO password_recoveries (handle_hash, request_id, sub, identifier_hash, \
				 browser_id_hash, stage, second_factor_verified, created_at) \
				 VALUES ('{handle}', '{request}', '7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01', '{}', '{}', \
				 '{stage}', {verified}, now())",
				hash('b'),
				hash('c')
			)
		};
		backend
			.exec(&insert(&hash('a'), "req-1", "second_factor", false))
			.await
			.expect("a recovery waiting for its factor");
		backend
			.exec(&insert(&hash('d'), "req-1", "new_password", true))
			.await
			.expect("a verified one");
		for (what, sql) in [
			("a duplicate handle", insert(&hash('a'), "req-1", "new_password", false)),
			("a malformed handle", insert("abc", "req-1", "new_password", false)),
			("an unknown stage", insert(&hash('e'), "req-1", "done", false)),
			("a factor pending yet verified", insert(&hash('f'), "req-1", "second_factor", true)),
			("an empty request", insert(&hash('9'), "", "new_password", false)),
		] {
			assert!(backend.exec(&sql).await.is_err(), "{what}");
		}
	},

	// The second-factor tables reject what the domain never writes
	the_second_factor_tables_reject_malformed_rows => |backend| {
		const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01";
		let pending = |handle: &str, request: &str, step: &str, close: &str| {
			format!(
				"INSERT INTO pending_logins (handle_hash, request_id, sub, identifier_hash, \
				 browser_id_hash, remember, close_sid, step, created_at) \
				 VALUES ('{handle}', '{request}', '{SUB}', '{}', '{}', false, {close}, '{step}', now())",
				hash('b'),
				hash('c')
			)
		};
		let code = |sub: &str, purpose: &str, stored: &str, attempts: i32| {
			format!(
				"INSERT INTO email_codes (sub, purpose, code_hash, issued_at, attempts) \
				 VALUES ('{sub}', '{purpose}', '{stored}', now(), {attempts})"
			)
		};
		backend
			.exec(&pending(&hash('a'), "req-1", "second_factor", "NULL"))
			.await
			.expect("valid pending login");
		backend.exec(&code(SUB, "second_factor", "salt$digest", 0)).await.expect("valid code");
		for (what, sql, expected) in [
			("handle in clear", pending("abc", "req-1", "second_factor", "NULL"), CHECK),
			("request with a slash", pending(&hash('d'), "a/b", "second_factor", "NULL"), CHECK),
			("unknown step", pending(&hash('e'), "req-1", "other", "NULL"), CHECK),
			("malformed close sid", pending(&hash('f'), "req-1", "enrollment", "'x'"), CHECK),
			("the same handle twice", pending(&hash('a'), "req-1", "second_factor", "NULL"), UNIQUE),
			("unknown purpose", code(SUB_B, "login", "salt$digest", 0), CHECK),
			("empty hash", code(SUB_B, "second_factor", "", 0), CHECK),
			("six attempts", code(SUB_B, "second_factor", "salt$digest", 6), CHECK),
			("negative attempts", code(SUB_B, "second_factor", "salt$digest", -1), CHECK),
			("two live codes for an account", code(SUB, "enrollment", "salt$digest", 0), UNIQUE),
			(
				"a send with a malformed sub",
				"INSERT INTO email_code_sends (sub, sent_at) VALUES ('u-42', now())".to_owned(),
				CHECK,
			),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), expected, "{what}");
		}
	},

	// NFR-007: neither the handle nor the code is stored in clear
	the_second_factor_state_stores_only_hashes => |backend| {
		use identity_provider::authentication::domain::{
			CodeHash, CodePurpose, EmailCode, IdentifierHash, NewPendingLogin, PendingLogin,
			PendingLoginHandle, PendingStep, Subject,
		};
		let sub = Subject::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01").unwrap();
		let handle = PendingLoginHandle::generate().unwrap();
		let browser = identity_provider::authentication::domain::BrowserId::generate().unwrap();
		let stores = backend.stores();
		let mut tx = stores.uow.begin().await.unwrap();
		tx.pending_logins()
			.save(&PendingLogin::begin(
				NewPendingLogin {
					hash: handle.hash(),
					request_id: "req-1".to_owned(),
					sub: sub.clone(),
					identifier: IdentifierHash::of("ana@yimall.co"),
					browser: browser.hash(),
					remember: false,
					close_session: None,
					step: PendingStep::SecondFactor,
					step_up: None,
				},
				at(0),
			))
			.await
			.unwrap();
		tx.email_codes()
			.save(&EmailCode::issue(
				sub,
				CodePurpose::SecondFactor,
				CodeHash::restore("salt$digest").unwrap(),
				at(0),
			))
			.await
			.unwrap();
		tx.commit().await.unwrap();
		let leaks = backend
			.count(&format!(
				"SELECT (SELECT count(*) FROM pending_logins p WHERE p::text LIKE '%{}%' \
				 OR p::text LIKE '%{}%' OR p::text LIKE '%ana@yimall%')",
				handle.expose(),
				browser.expose()
			))
			.await;
		assert_eq!(leaks, 0);
		let stored = backend
			.count(&format!(
				"SELECT count(*) FROM pending_logins WHERE handle_hash = '{}'",
				handle.hash().as_str()
			))
			.await;
		assert_eq!(stored, 1);
	},

	// NFR-007: the identifier of a failed attempt is never stored in clear
	the_lockout_stores_only_the_identifier_hash => |backend| {
		use identity_provider::authentication::domain::{AttemptKey, IdentifierHash, SourceIp};
		let key = AttemptKey::of("ana@yimall.co", SourceIp::new("203.0.113.5".parse().unwrap()));
		let stores = backend.stores();
		let mut tx = stores.uow.begin().await.unwrap();
		tx.login_attempts().add_failure(&key, at(0)).await.unwrap();
		tx.login_attempts().block(&key, at(300)).await.unwrap();
		tx.commit().await.unwrap();
		let leaks = backend
			.count(
				"SELECT (SELECT count(*) FROM login_failures f WHERE f::text LIKE '%ana@yimall%') \
				 + (SELECT count(*) FROM login_blocks b WHERE b::text LIKE '%ana@yimall%')",
			)
			.await;
		assert_eq!(leaks, 0);
		let stored = backend
			.count(&format!(
				"SELECT count(*) FROM login_failures WHERE identifier_hash = '{}'",
				IdentifierHash::of("ana@yimall.co").as_str()
			))
			.await;
		assert_eq!(stored, 1);
	},

	// Migrating again changes nothing (idempotent)
	migrating_twice_changes_nothing => |backend| {
		migrate(&backend.pool).await.expect("second migration");
		let rows = backend
			.count(&format!("SELECT count(*) FROM \"{}\".seaql_migrations", backend.schema))
			.await;
		assert_eq!(rows, i64::try_from(migration_count()).unwrap());
	},

	// Two simultaneous startups do not step on each other (advisory lock)
	concurrent_migrations_serialize => |backend| {
		let (a, b) = tokio::join!(migrate(&backend.pool), migrate(&backend.pool));
		a.expect("first");
		b.expect("second");
	},


	// NFR-010: the audit trail is immutable and permanent
	the_audit_trail_rejects_update_delete_and_truncate => |backend| {
		backend
			.exec(&audit_row("login_blocked", "NULL", "NULL", "NULL", Some(UUID_A)))
			.await
			.expect("a valid row");
		for sql in [
			"UPDATE audit_events SET cause = 'x'",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			let error = backend.exec(sql).await.expect_err(sql);
			assert_eq!(sqlstate(&error), "23000", "{sql}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM audit_events").await, 1);
	},

	// FR-085, FR-106: the shape of each row is a database rule too
	the_audit_trail_rejects_malformed_rows => |backend| {
		let sub = format!("'{SUB_A}'");
		let sid_ok = format!("'{}'", sid('a'));
		for (what, sql) in [
			("an unknown type", audit_row("login_ok", "NULL", "NULL", "NULL", None)),
			("a login without sub", audit_row("login_succeeded", "NULL", &sid_ok, "NULL", Some(UUID_A))),
			("a login without sid", audit_row("login_succeeded", &sub, "NULL", "NULL", Some(UUID_A))),
			("a closing without cause", audit_row("session_closed", &sub, &sid_ok, "NULL", Some(UUID_A))),
			("a closing with a made-up cause", audit_row("session_closed", &sub, &sid_ok, "'because'", Some(UUID_A))),
			("a published event without its outbox id", audit_row("login_blocked", "NULL", "NULL", "NULL", None)),
			("a local event with an outbox id", audit_row("credentials_rejected", "NULL", "NULL", "NULL", Some(UUID_A))),
			("a malformed sub", audit_row("login_blocked", "'not-a-sub'", "NULL", "NULL", Some(UUID_A))),
			("a cause on a kind that has none", audit_row("login_blocked", "NULL", "NULL", "'x'", Some(UUID_A))),
			("an administrator on another kind", audit_row_with("login_blocked", "administrator_id", "'root'", Some(UUID_A))),
			("a query without administrator", audit_row("audit_queried", "NULL", "NULL", "NULL", None)),
		] {
			let error = backend.exec(&sql).await.expect_err(what);
			assert_eq!(sqlstate(&error), CHECK, "{what}");
		}
		// the same outbox id twice is the same event
		backend
			.exec(&audit_row("login_blocked", "NULL", "NULL", "NULL", Some(UUID_A)))
			.await
			.expect("first");
		let error = backend
			.exec(&audit_row("login_blocked", "NULL", "NULL", "NULL", Some(UUID_A)))
			.await
			.expect_err("duplicate");
		assert_eq!(sqlstate(&error), UNIQUE);
		// a local event and the query of the trail are valid as such
		backend
			.exec(&audit_row("credentials_rejected", "NULL", "NULL", "NULL", None))
			.await
			.expect("local");
		backend
			.exec(&audit_row_with("audit_queried", "administrator_id", "'root'", None))
			.await
			.expect("query");
	},

	// ADR-002: the connection fixes the `search_path` to the context schema
	the_connection_search_path_is_the_context_schema => |backend| {
		let row = backend.one("SELECT current_schema()").await;
		let current: String = row.try_get_by_index(0).expect("text");
		assert_eq!(current, backend.schema);
	},
}

// ADR-002: migrating creates nothing in `public`
#[tokio::test(flavor = "multi_thread")]
async fn migrating_creates_nothing_in_public() {
	let Some(url) = test_database_url("migrating_creates_nothing_in_public") else {
		return;
	};
	let backend = PgBackend::create_unmigrated(&url).await;
	let before = public_objects(&url).await;
	migrate(&backend.pool).await.expect("migrations");
	assert_eq!(public_objects(&url).await, before);
}

/// Tables, views, sequences and functions of the `public` schema.
async fn public_objects(url: &str) -> i64 {
	let admin = Database::connect(url).await.expect("connection");
	let row = admin
		.query_one_raw(sea_orm::Statement::from_string(
			sea_orm::DbBackend::Postgres,
			"SELECT (SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
			 WHERE n.nspname = 'public') + (SELECT count(*) FROM pg_proc p JOIN pg_namespace n \
			 ON n.oid = p.pronamespace WHERE n.nspname = 'public')",
		))
		.await
		.expect("query")
		.expect("one row");
	row.try_get_by_index::<i64>(0).expect("integer")
}

// The default schema is the ADR-002 one and `public` is refused
#[tokio::test(flavor = "multi_thread")]
async fn the_default_schema_is_the_adr002_one_and_public_is_refused() {
	assert_eq!(SCHEMA, "idp_authentication");
	let Some(url) = test_database_url("the_default_schema_is_the_adr002_one_and_public_is_refused")
	else {
		return;
	};
	let error = connect_pool_in_schema(&url, "public", PoolSettings::default())
		.await
		.err()
		.expect("public is not valid");
	assert!(matches!(error, StorageInitError::InvalidSchema));
}
