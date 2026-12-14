//! US-022 y US-025 (FR-073, FR-074, FR-105, FR-107; BR-025, BR-033, ADR-004):
//! los hechos de `identity-and-accounts` dejan, **en la misma transacción**,
//! su evento en la auditoría local y en el *outbox*; la consulta del
//! administrador y la limpieza periódica. Se ejecuta siempre contra memoria
//! y, con `TEST_DATABASE_URL`, contra PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::atomic::Ordering;

use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD};
use identity_provider::identity_and_accounts::application::ports::{
	AUDIT_PAGE_SIZE, AuditEventFilter, Clock,
};
use identity_provider::identity_and_accounts::application::{
	AuditQueryError, CodeOutcome, PurgeExpired, RawAuditFilters,
};
use identity_provider::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AccountState, AdminRole, AuditActor, AuditKind, RequestContext,
	SecretText, SourceIp, TotpSecret, step_of,
};
use identity_provider::identity_and_accounts::infrastructure::TOTP_KEY_VAR;
use identity_provider::outbox::PendingMessage;
use identity_provider::shared_kernel::Timestamp;

const ANA: &str = "ana@yimall.co";
const KEY_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const TOKEN: &str = "token-de-administracion-de-prueba";
const IP: &str = "203.0.113.7";

fn ip() -> SourceIp {
	SourceIp::new(IP.parse::<IpAddr>().unwrap())
}

fn context() -> RequestContext {
	RequestContext::none()
		.with_ip(ip())
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

fn admin() -> String {
	format!("Bearer {TOKEN}")
}

/// Eventos de auditoría, del más antiguo al más reciente.
async fn audit(h: &Harness) -> Vec<AccountAuditEvent> {
	let mut events = h
		.adapters
		.audit_queries
		.search(&AuditEventFilter::default(), 1)
		.await
		.expect("consultar")
		.events;
	events.reverse();
	events
}

fn kinds(events: &[AccountAuditEvent]) -> Vec<&'static str> {
	events.iter().map(|e| e.kind().as_str()).collect()
}

async fn outbox(h: &Harness) -> Vec<PendingMessage> {
	h.adapters.outbox.pending().await.expect("outbox")
}

fn outbox_types(messages: &[PendingMessage]) -> Vec<String> {
	messages
		.iter()
		.map(|m| m.message.event_type.clone())
		.collect()
}

async fn active(h: &Harness, email: &str) -> AccountId {
	h.seed_credentials(email, PASSWORD, AccountState::Active, AdminRole::NotGranted)
		.await
		.id()
		.clone()
}

fn with_totp(
	h: &Harness,
) -> identity_provider::identity_and_accounts::infrastructure::IdentityAdapters {
	h.adapters
		.clone()
		.with_totp_key_from_lookup(|name| (name == TOTP_KEY_VAR).then(|| KEY_B64.to_owned()))
		.expect("clave válida")
}

fn code_for(h: &Harness, secret: &SecretText, offset: i64) -> SecretText {
	let secret = TotpSecret::from_base32(secret.expose()).unwrap();
	secret.code_at_step(step_of(h.clock.now()) + offset)
}

mod flows {
	use super::*;

	// FR-107 @US-025: el alta publica `account_registered` y
	// `registration_code_sent`, con la IP, en auditoría y outbox
	pub async fn registering_publishes_the_account_and_the_code_events(h: Harness) {
		h.register_account
			.execute_with_context(Harness::command(ANA, None, PASSWORD, IP), &context())
			.await
			.expect("alta");
		let events = audit(&h).await;
		assert_eq!(
			kinds(&events),
			["account_registered", "registration_code_sent"]
		);
		for event in &events {
			assert_eq!(event.ip(), Some(ip()));
			assert_eq!(
				event.user_agent().unwrap().as_str(),
				"Mozilla/5.0 (X11; Linux)"
			);
			assert!(
				matches!(event.actor(), AuditActor::Account(id) if Some(id) == event.subject())
			);
		}
		let pending = outbox(&h).await;
		assert_eq!(
			outbox_types(&pending),
			["account_registered", "registration_code_sent"]
		);
		let account = h.account(ANA).await.unwrap();
		for message in &pending {
			assert_eq!(message.message.aggregate_id, account.id().as_str());
			assert_eq!(message.message.payload["sub"], account.id().as_str());
			assert_eq!(message.message.payload["ip"], IP);
		}
	}

	// FR-073: un fallo del envío del código queda auditado y publicado
	pub async fn a_failed_mail_is_audited_and_published(h: Harness) {
		h.fail_sends.store(true, Ordering::SeqCst);
		h.register_account
			.execute_with_context(Harness::command(ANA, None, PASSWORD, IP), &context())
			.await
			.expect("el alta se acepta aunque el envío falle");
		let events = audit(&h).await;
		assert_eq!(
			kinds(&events),
			["account_registered", "registration_code_failed"]
		);
		assert_eq!(
			outbox_types(&outbox(&h).await),
			["account_registered", "registration_code_failed"]
		);
	}

	// FR-107: verificar el correo publica `email_verified`
	pub async fn verifying_the_email_publishes_email_verified(h: Harness) {
		let accepted = h.register(ANA, None, IP).await.expect("alta");
		let code = h.last_code(ANA);
		h.verify_email
			.execute_with_context(Some(&accepted.browser_token), &code, &context())
			.await
			.expect("verificar");
		let events = audit(&h).await;
		assert_eq!(events.last().unwrap().kind(), AuditKind::EmailVerified);
		assert_eq!(events.last().unwrap().ip(), Some(ip()));
		assert_eq!(
			outbox_types(&outbox(&h).await).last().unwrap(),
			"email_verified"
		);
	}

	// FR-107, FR-105: resultado de credenciales con `sub` conocido; un correo
	// desconocido no tiene `sub` y no genera evento
	pub async fn credential_results_are_published_only_for_a_known_sub(h: Harness) {
		let id = active(&h, ANA).await;
		let ok = h
			.credentials
			.execute_with_context(ANA, &SecretText::new(PASSWORD), &context())
			.await
			.unwrap();
		let bad = h
			.credentials
			.execute_with_context(ANA, &SecretText::new("Otra.Clave99x"), &context())
			.await
			.unwrap();
		let unknown = h
			.credentials
			.execute_with_context("nadie@yimall.co", &SecretText::new(PASSWORD), &context())
			.await
			.unwrap();
		let _ = (ok, bad, unknown);
		let events = audit(&h).await;
		assert_eq!(
			kinds(&events),
			["credentials_verified", "credentials_rejected"]
		);
		for event in &events {
			assert_eq!(event.subject(), Some(&id));
			assert_eq!(event.ip(), Some(ip()));
			assert_eq!(event.actor(), &AuditActor::Context("authentication".into()));
		}
	}

	// FR-074, FR-105: IP y navegador ausentes se guardan ausentes; el
	// navegador se sanea y se recorta a 256 caracteres
	pub async fn the_user_agent_is_sanitized_and_absent_values_stay_absent(h: Harness) {
		active(&h, ANA).await;
		let long = format!("Agente\u{0}\u{7}\u{202e}{}", "x".repeat(400));
		h.credentials
			.execute_with_context(
				ANA,
				&SecretText::new(PASSWORD),
				&RequestContext::none().with_user_agent(&long),
			)
			.await
			.unwrap();
		h.credentials
			.execute(ANA, &SecretText::new(PASSWORD))
			.await
			.unwrap();
		let events = audit(&h).await;
		let agent = events[0].user_agent().expect("navegador").as_str();
		assert!(agent.chars().count() <= 256, "{}", agent.chars().count());
		assert!(agent.starts_with("Agente"));
		assert!(!agent.chars().any(|c| c.is_control() || c == '\u{202e}'));
		assert_eq!(events[0].ip(), None);
		assert_eq!(events[1].ip(), None);
		assert_eq!(events[1].user_agent(), None);
	}

	// FR-107 @decisión 13: factores, códigos de respaldo y TOTP
	pub async fn factor_events_are_published_with_their_literals(h: Harness) {
		let adapters = with_totp(&h);
		let id = active(&h, ANA).await;
		let enrollment = adapters.enroll_totp().execute(&id).await.unwrap();
		// Pendiente: sin evento.
		assert!(audit(&h).await.is_empty());
		let confirm = adapters.confirm_totp();
		assert_eq!(
			confirm
				.execute_with_context(&id, &code_for(&h, &enrollment.secret, 0), &context())
				.await
				.unwrap(),
			CodeOutcome::Accepted
		);
		h.advance(30);
		let verify = adapters.verify_totp();
		assert_eq!(
			verify
				.execute_with_context(&id, &code_for(&h, &enrollment.secret, 0), &context())
				.await
				.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(
			verify
				.execute_with_context(&id, &code_for(&h, &enrollment.secret, 50), &context())
				.await
				.unwrap(),
			CodeOutcome::Rejected
		);
		let codes = adapters
			.generate_backup_codes()
			.execute_with_context(&id, &context())
			.await
			.unwrap();
		adapters
			.use_backup_code()
			.execute_with_context(&id, &SecretText::new(codes[0].expose()), &context())
			.await
			.unwrap();
		// Un código de respaldo equivocado no tiene literal.
		adapters
			.use_backup_code()
			.execute_with_context(&id, &SecretText::new("ZZZZZZZZZZ"), &context())
			.await
			.unwrap();
		assert_eq!(
			kinds(&audit(&h).await),
			[
				"second_factor_confirmed",
				"totp_verified",
				"totp_rejected",
				"backup_codes_generated",
				"backup_code_used",
			]
		);
		assert_eq!(
			outbox_types(&outbox(&h).await),
			[
				"second_factor_confirmed",
				"totp_verified",
				"totp_rejected",
				"backup_codes_generated",
				"backup_code_used",
			]
		);
	}

	// FR-041: el alta directa de un factor es `second_factor_enrolled`
	pub async fn storing_a_factor_publishes_second_factor_enrolled(h: Harness) {
		let id = active(&h, ANA).await;
		h.adapters
			.store_email_factor()
			.execute_with_context(&id, &context())
			.await
			.unwrap();
		// Idempotente: el segundo intento no es un hecho nuevo.
		h.adapters
			.store_email_factor()
			.execute_with_context(&id, &context())
			.await
			.unwrap();
		assert_eq!(kinds(&audit(&h).await), ["second_factor_enrolled"]);
		assert_eq!(outbox_types(&outbox(&h).await), ["second_factor_enrolled"]);
	}

	// US-025: nada de perfil ni credenciales en lo publicado; el identificador
	// de origen es único y es el que guarda la auditoría
	pub async fn payloads_carry_no_personal_data_or_credentials_and_ids_are_unique(h: Harness) {
		let accepted = h.register(ANA, Some("Anita"), IP).await.expect("alta");
		let code = h.last_code(ANA);
		h.verify_email
			.execute_with_context(Some(&accepted.browser_token), &code, &context())
			.await
			.unwrap();
		h.credentials
			.execute_with_context(ANA, &SecretText::new(PASSWORD), &context())
			.await
			.unwrap();
		let pending = outbox(&h).await;
		assert!(pending.len() >= 4);
		let mut ids = HashSet::new();
		for message in &pending {
			assert!(ids.insert(message.message.event_id.as_str().to_owned()));
			let text = message.message.payload.to_string();
			for forbidden in [
				ANA,
				"Anita",
				"Gómez",
				PASSWORD,
				code.as_str(),
				"argon2",
				"1990",
			] {
				assert!(!text.contains(forbidden), "{forbidden} en {text}");
			}
			let object = message.message.payload.as_object().unwrap();
			for key in object.keys() {
				assert!(
					[
						"event_type",
						"sub",
						"actor",
						"occurred_at",
						"ip",
						"user_agent"
					]
					.contains(&key.as_str()),
					"clave inesperada {key}"
				);
			}
			assert!(
				identity_provider::identity_and_accounts::domain::AuditKind::parse(
					&message.message.event_type
				)
				.is_some_and(|kind| kind.is_published())
			);
		}
		let from_audit: HashSet<String> = audit(&h)
			.await
			.iter()
			.filter_map(|e| e.source_event_id().map(str::to_owned))
			.collect();
		assert_eq!(from_audit, ids);
	}

	// FR-095: `account_queried` solo cuando se devuelve la cuenta
	pub async fn account_queried_is_published_only_when_an_account_is_returned(h: Harness) {
		let id = active(&h, ANA).await;
		let query = h.adapters.query_account();
		assert!(
			query
				.execute_with_context(&id, &context())
				.await
				.unwrap()
				.is_some()
		);
		assert!(
			query
				.execute_with_context(&AccountId::generate().unwrap(), &context())
				.await
				.unwrap()
				.is_none()
		);
		let events = audit(&h).await;
		assert_eq!(kinds(&events), ["account_queried"]);
		assert_eq!(
			events[0].actor(),
			&AuditActor::Context("authorization".into())
		);
	}

	// US-022 @decisión 14: filtros, orden, páginas de 100 y autoauditoría
	pub async fn the_admin_query_filters_orders_pages_and_audits_itself(h: Harness) {
		let a = active(&h, ANA).await;
		let b = active(&h, "eva@yimall.co").await;
		let verify = &h.credentials;
		let other = RequestContext::none().with_ip(SourceIp::new("198.51.100.9".parse().unwrap()));
		verify
			.execute_with_context(ANA, &SecretText::new(PASSWORD), &context())
			.await
			.unwrap();
		h.advance(10);
		verify
			.execute_with_context("eva@yimall.co", &SecretText::new("Mala.Clave99x"), &other)
			.await
			.unwrap();
		h.advance(10);
		verify
			.execute_with_context(ANA, &SecretText::new("Mala.Clave99x"), &context())
			.await
			.unwrap();
		let query = h.adapters.query_account_audit_events();
		let auth = admin();
		let run = |filters: RawAuditFilters| {
			let query = &query;
			let auth = auth.clone();
			async move {
				query
					.execute(Some(&auth), &filters, &RequestContext::none())
					.await
			}
		};

		let all = run(RawAuditFilters::default()).await.unwrap();
		assert_eq!(all.page, 1);
		let kinds_all: Vec<_> = all
			.result
			.events
			.iter()
			.map(|e| e.kind().as_str())
			.collect();
		assert_eq!(
			kinds_all,
			[
				"credentials_rejected",
				"credentials_rejected",
				"credentials_verified"
			],
			"más reciente primero"
		);
		let by_sub = run(RawAuditFilters {
			sub: Some(b.as_str().to_owned()),
			..RawAuditFilters::default()
		})
		.await
		.unwrap();
		assert_eq!(by_sub.result.events.len(), 1);
		let by_ip = run(RawAuditFilters {
			ip: Some("198.51.100.9".into()),
			..RawAuditFilters::default()
		})
		.await
		.unwrap();
		assert_eq!(by_ip.result.events.len(), 1);
		let by_type = run(RawAuditFilters {
			kind: Some("credentials_verified".into()),
			sub: Some(a.as_str().to_owned()),
			..RawAuditFilters::default()
		})
		.await
		.unwrap();
		assert_eq!(by_type.result.events.len(), 1);
		let from = Timestamp::from_epoch_secs(harness::T0 + 15);
		let by_date = run(RawAuditFilters {
			from: Some(
				identity_provider::identity_and_accounts::application::instant::format_rfc3339(
					from,
				),
			),
			kind: Some("credentials_rejected".into()),
			..RawAuditFilters::default()
		})
		.await
		.unwrap();
		assert_eq!(by_date.result.events.len(), 1);

		// Cada consulta quedó auditada (BR-025): administrador como actor.
		let queries: Vec<_> = audit(&h)
			.await
			.into_iter()
			.filter(|e| e.kind() == AuditKind::AuditQueried)
			.collect();
		assert_eq!(queries.len(), 5);
		assert!(
			queries
				.iter()
				.all(|e| matches!(e.actor(), AuditActor::Administrator(_)))
		);
		assert!(queries.iter().any(|e| e.subject() == Some(&b)));
		// Y no se publica (no tiene literal del catálogo).
		assert!(
			outbox_types(&outbox(&h).await)
				.iter()
				.all(|t| t != "audit_queried")
		);

		// Sin credencial, ni se lee ni se audita.
		let before = audit(&h).await.len();
		let denied = query
			.execute(None, &RawAuditFilters::default(), &RequestContext::none())
			.await;
		assert!(matches!(denied, Err(AuditQueryError::Authentication(_))));
		let bad = query
			.execute(
				Some(&auth),
				&RawAuditFilters {
					page: Some("0".into()),
					..RawAuditFilters::default()
				},
				&RequestContext::none(),
			)
			.await;
		assert!(matches!(bad, Err(AuditQueryError::InvalidFilter(_))));
		assert_eq!(audit(&h).await.len(), before);
	}

	// US-022: páginas de 100 con `has_more`
	pub async fn the_admin_query_pages_by_one_hundred(h: Harness) {
		let id = active(&h, ANA).await;
		let query = h.adapters.query_account();
		for _ in 0..(AUDIT_PAGE_SIZE + 5) {
			query.execute(&id).await.unwrap();
		}
		let list = h.adapters.query_account_audit_events();
		let auth = admin();
		let page = |n: &str| RawAuditFilters {
			kind: Some("account_queried".into()),
			page: Some(n.into()),
			..RawAuditFilters::default()
		};
		let first = list
			.execute(Some(&auth), &page("1"), &RequestContext::none())
			.await
			.unwrap();
		assert_eq!(first.result.events.len(), 100);
		assert!(first.result.has_more);
		let second = list
			.execute(Some(&auth), &page("2"), &RequestContext::none())
			.await
			.unwrap();
		assert_eq!(second.result.events.len(), 5);
		assert!(!second.result.has_more);
	}

	// BR-033: el hecho, su auditoría y su evento viven o mueren juntos
	pub async fn a_dropped_transaction_discards_the_fact_the_audit_and_the_event(h: Harness) {
		use identity_provider::outbox::NewOutboxMessage;
		let id = AccountId::generate().unwrap();
		let at = Timestamp::from_epoch_secs(harness::T0);
		let write = |kind: AuditKind| {
			let event = AccountAuditEvent::of_account(
				kind,
				id.clone(),
				AuditActor::System,
				&RequestContext::none(),
				at,
			);
			(
				event,
				NewOutboxMessage {
					schema_version: 1,
					event_type: kind.as_str().to_owned(),
					aggregate_type: "account".to_owned(),
					aggregate_id: id.as_str().to_owned(),
					payload: serde_json::json!({"sub": id.as_str()}),
					occurred_at: at,
				},
			)
		};
		let (event, message) = write(AuditKind::AccountRegistered);
		let mut tx = h.unit_of_work.begin().await.unwrap();
		tx.audit().append(&event).await.unwrap();
		tx.outbox().enqueue(message).await.unwrap();
		drop(tx);
		assert!(audit(&h).await.is_empty());
		assert!(outbox(&h).await.is_empty());

		let (event, message) = write(AuditKind::AccountRegistered);
		let mut tx = h.unit_of_work.begin().await.unwrap();
		tx.audit().append(&event).await.unwrap();
		tx.outbox().enqueue(message).await.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(audit(&h).await.len(), 1);
		assert_eq!(outbox(&h).await.len(), 1);
	}

	// Limpieza: solo lo vencido; nunca cuentas ni auditoría
	pub async fn housekeeping_purges_only_expired_counters(h: Harness) {
		let accepted = h.register(ANA, None, IP).await.expect("alta");
		let _ = accepted;
		let purge = PurgeExpired::new(h.clock.clone(), h.adapters.housekeeping.clone());
		// Recién creado: nada vence.
		assert_eq!(purge.run_once().await.unwrap().total(), 0);
		h.advance(2 * 3600);
		let report = purge.run_once().await.unwrap();
		assert_eq!(report.registration_attempts, 1);
		assert_eq!(report.verification_sends, 1);
		assert_eq!(report.verifications, 0, "la verificación vive 24 h");
		h.advance(24 * 3600);
		assert_eq!(purge.run_once().await.unwrap().verifications, 1);
		assert!(h.account(ANA).await.is_some());
		assert_eq!(audit(&h).await.len(), 2);
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					let adapters = backend.adapters().with_admin_token(Some(TOKEN));
					flows::$name(Harness::from_adapters(adapters, backend.uow())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					let adapters = backend.adapters().with_admin_token(Some(TOKEN));
					flows::$name(Harness::from_adapters(adapters, backend.uow())).await;
				}
			)+
		}
	};
}

flow_tests!(
	registering_publishes_the_account_and_the_code_events,
	a_failed_mail_is_audited_and_published,
	verifying_the_email_publishes_email_verified,
	credential_results_are_published_only_for_a_known_sub,
	the_user_agent_is_sanitized_and_absent_values_stay_absent,
	factor_events_are_published_with_their_literals,
	storing_a_factor_publishes_second_factor_enrolled,
	payloads_carry_no_personal_data_or_credentials_and_ids_are_unique,
	account_queried_is_published_only_when_an_account_is_returned,
	the_admin_query_filters_orders_pages_and_audits_itself,
	the_admin_query_pages_by_one_hundred,
	a_dropped_transaction_discards_the_fact_the_audit_and_the_event,
	housekeeping_purges_only_expired_counters,
);

// BR-033, FR-107: si el almacenamiento rechaza la confirmación, ni el hecho
// ni su auditoría ni su evento quedan (memoria; en PostgreSQL lo cubre el
// contrato de almacenamiento con transacciones abandonadas)
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_commit_leaves_no_fact_no_audit_and_no_event() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	backend.store().fail_next_commit();
	let attempt = h
		.register_account
		.execute_with_context(Harness::command(ANA, None, PASSWORD, IP), &context())
		.await;
	assert!(attempt.is_err());
	assert!(h.account(ANA).await.is_none());
	assert!(audit(&h).await.is_empty());
	assert!(outbox(&h).await.is_empty());
}

// US-022: si la consulta no puede auditarse, no se entrega ningún dato
#[tokio::test(flavor = "multi_thread")]
async fn an_unauditable_query_returns_no_data() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(
		backend.adapters().with_admin_token(Some(TOKEN)),
		backend.uow(),
	);
	active(&h, ANA).await;
	h.adapters
		.query_account()
		.execute(&h.account(ANA).await.unwrap().id().clone())
		.await
		.unwrap();
	let before = audit(&h).await.len();
	backend.store().fail_next_commit();
	let outcome = h
		.adapters
		.query_account_audit_events()
		.execute(
			Some(&admin()),
			&RawAuditFilters::default(),
			&RequestContext::none(),
		)
		.await;
	assert!(matches!(outcome, Err(AuditQueryError::Unavailable(_))));
	assert_eq!(audit(&h).await.len(), before);
}

// FR-105 / decisión 13: una confirmación fallida de un rechazo no cambia el
// resultado (no se concede ni se niega por la auditoría)
#[tokio::test(flavor = "multi_thread")]
async fn an_unrecordable_rejection_does_not_change_the_outcome() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	active(&h, ANA).await;
	backend.store().fail_next_commit();
	let bad = h
		.credentials
		.execute_with_context(ANA, &SecretText::new("Mala.Clave99x"), &context())
		.await
		.expect("el rechazo se devuelve igual");
	assert!(matches!(
		bad,
		identity_provider::identity_and_accounts::application::CredentialsOutcome::Rejected
	));
}
