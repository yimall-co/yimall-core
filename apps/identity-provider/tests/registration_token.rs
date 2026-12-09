//! US-008 (registro con initial access token) y US-009 (límite por IP):
//! consumo del token, atomicidad, concurrencia y orden de las comprobaciones.

mod common;

use std::sync::Barrier;
use std::thread;

use common::*;
use identity_provider::client_registry::application::RegistryConfig;
use identity_provider::client_registry::application::ports::{Clock, DomainEvent};
use identity_provider::client_registry::domain::{
	ClientEvent, InitialAccessTokenEvent, RegistrationRateLimit,
};
use serde_json::json;

const TOKEN: &str = "iat-7Q2x";
const DAY: i64 = 86_400;
const MIN: i64 = 60;

fn m2m_with_jwks_uri() -> serde_json::Value {
	merge(
		m2m_body(),
		json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://bot.ejemplo.co/jwks.json",
		}),
	)
}

// ---- US-008 -----------------------------------------------------------------

// FR-008, BR-003: un cliente confidencial con client_credentials se registra con token
#[tokio::test]
async fn fr008_br003_a_confidential_client_registers_client_credentials_with_a_token() {
	let bodies = [
		m2m_body(),
		merge(
			m2m_body(),
			json!({ "token_endpoint_auth_method": "client_secret_post" }),
		),
		m2m_with_jwks_uri(),
	];
	for body in bodies {
		let fx = Fixture::new();
		fx.issue_token(TOKEN).await;
		fx.advance(60 * MIN);
		let json = ok_json(fx.register_with_token(TOKEN, &body).await);
		let stored = fx
			.client(json["client_id"].as_str().unwrap())
			.await
			.unwrap();
		assert_eq!(stored.origin().as_str(), "token");
		assert_eq!(stored.trust_level().as_str(), "third_party");
	}
}

// FR-009, BR-004, FR-054: el token queda usado tras crear el cliente
#[tokio::test]
async fn fr009_br004_the_token_is_marked_used_after_creating_the_client() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.advance(60 * MIN);
	ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.token(TOKEN).await.used_at(), Some(ts(T0 + 60 * MIN)));
	assert_eq!(fx.completed_registrations(IP_A).await, 1);
}

// FR-008, D-10: un token antes de expirar sigue siendo válido
#[tokio::test]
async fn fr008_d10_a_token_just_before_expiry_is_still_valid() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.advance(DAY - MIN);
	assert!(fx.register_with_token(TOKEN, &m2m_body()).await.is_ok());
}

// FR-010, BR-004: un token inexistente se rechaza con 401 sin crear el cliente
#[tokio::test]
async fn fr010_an_unknown_token_is_rejected() {
	let fx = Fixture::new();
	assert_unauthenticated(fx.register_with_token("no-existe-123", &m2m_body()).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-010, FR-072, BR-004: un token expirado (24 h y 1 s) se rechaza
#[tokio::test]
async fn fr010_fr072_an_expired_token_is_rejected() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.advance(DAY + 1);
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.client_count().await, 0);
	assert!(
		fx.token(TOKEN).await.used_at().is_none(),
		"expirado no es usado"
	);
}

// FR-010, D-10: en el instante exacto de las 24 h el token ya no vale
#[tokio::test]
async fn fr010_d10_a_token_at_exactly_24h_is_no_longer_valid() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.advance(DAY);
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
}

// FR-010, FR-009: un token ya usado se rechaza
#[tokio::test]
async fn fr010_a_used_token_is_rejected() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.client_count().await, 1);
}

// FR-010, FR-090: un token revocado se rechaza
#[tokio::test]
async fn fr010_fr090_a_revoked_token_is_rejected() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.revoke_token(TOKEN).await;
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-010: con un token inválido se responde 401 antes de validar los
// metadatos, y no se produce ningún efecto
#[tokio::test]
async fn fr010_an_invalid_token_is_decided_before_metadata_validation() {
	let fx = Fixture::new();
	let invalid_body = web_body_with(json!({ "grant_types": ["implicit"] }));
	assert_unauthenticated(fx.register_with_token("no-existe-123", &invalid_body).await);
	assert!(fx.audit().await.is_empty());
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// FR-009, FR-010: dos registros simultáneos con el mismo token crean un solo cliente
#[tokio::test(flavor = "multi_thread")]
async fn fr009_fr010_two_simultaneous_registrations_with_one_token_create_one_client() {
	for _ in 0..20 {
		let fx = Fixture::new();
		fx.issue_token(TOKEN).await;
		let barrier = Barrier::new(2);
		let handle = tokio::runtime::Handle::current();
		let results = thread::scope(|scope| {
			let handles: Vec<_> = [IP_A, IP_B]
				.into_iter()
				.map(|ip_addr| {
					let (fx, barrier) = (&fx, &barrier);
					let handle = &handle;
					scope.spawn(move || {
						handle.block_on(async {
							barrier.wait();
							fx.register_as(ip_addr, Some(TOKEN), &m2m_body()).await
						})
					})
				})
				.collect();
			handles
				.into_iter()
				.map(|handle| handle.join().expect("el hilo no debe entrar en pánico"))
				.collect::<Vec<_>>()
		});
		let created = results.iter().filter(|r| r.is_ok()).count();
		assert_eq!(created, 1, "{results:?}");
		let rejected = results
			.into_iter()
			.find_map(Result::err)
			.expect("uno falla");
		assert!(
			matches!(
				rejected,
				identity_provider::shared_kernel::DomainError::Unauthenticated { .. }
			),
			"{rejected:?}"
		);
		assert_eq!(fx.client_count().await, 1);
		assert_eq!(
			fx.audit_types()
				.await
				.iter()
				.filter(|t| *t == "initial_access_token_used")
				.count(),
			1
		);
	}
}

// FR-009, SPEC sección 13: si falla el almacenamiento el token no queda usado
#[tokio::test]
async fn fr009_a_storage_failure_does_not_consume_the_token() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.store.fail_next_commit();
	assert_unavailable(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert!(fx.token(TOKEN).await.used_at().is_none());
	assert_eq!(fx.client_count().await, 0);
	// Solo queda la emisión del token (FR-088): el registro fallido no deja nada.
	assert_eq!(fx.audit_types().await, vec!["initial_access_token_issued"]);
	assert_eq!(fx.publisher.published().len(), 1);
	// Y puede reintentarse con el mismo token.
	assert!(fx.register_with_token(TOKEN, &m2m_body()).await.is_ok());
}

// FR-011, BR-004: un registro con token que falla la validación consume el token
#[tokio::test]
async fn fr011_br004_a_failed_validation_consumes_the_token() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.advance(60 * MIN);
	let body = web_body_with(json!({
		"redirect_uris": ["https://panel.ejemplo.co/callback#inicio"],
	}));
	assert_invalid_redirect_uri(fx.register_with_token(TOKEN, &body).await);
	assert_eq!(fx.client_count().await, 0);
	assert_eq!(fx.token(TOKEN).await.used_at(), Some(ts(T0 + 60 * MIN)));
	// D-13: el uso del token se audita; no hay evento de la operación rechazada.
	assert_eq!(
		fx.audit_types().await,
		vec!["initial_access_token_issued", "initial_access_token_used"]
	);
	// Un intento fallido no cuenta como registro completado (FR-053).
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// FR-010, FR-011: el token consumido por un intento fallido no sirve para otro
#[tokio::test]
async fn fr010_fr011_a_token_burned_by_a_failed_attempt_is_not_reusable() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	let invalid = web_body_with(json!({ "subject_type": "pairwise" }));
	assert_invalid_client_metadata(fx.register_with_token(TOKEN, &invalid).await);
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-011: cada tipo de fallo de validación consume el token: cuerpo inválido
// (FR-012), software_statement (FR-014, D-15) y jwks_uri inaccesible (FR-092)
#[tokio::test]
async fn fr011_every_kind_of_validation_failure_consumes_the_token() {
	// FR-012: cuerpo que no es JSON
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	assert_invalid_client_metadata(fx.register_raw(IP_A, Some(TOKEN), b"no es json").await);
	assert!(fx.token(TOKEN).await.used_at().is_some(), "FR-012");

	// FR-014, D-15: software_statement
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	let body = merge(m2m_body(), json!({ "software_statement": "a.b.c" }));
	assert_invalid_software_statement(fx.register_with_token(TOKEN, &body).await);
	assert!(fx.token(TOKEN).await.used_at().is_some(), "FR-014");
	assert_eq!(fx.client_count().await, 0);

	// FR-092: jwks_uri inaccesible
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.jwks.set_unreachable("https://bot.ejemplo.co/jwks.json");
	assert_invalid_client_metadata(fx.register_with_token(TOKEN, &m2m_with_jwks_uri()).await);
	assert!(fx.token(TOKEN).await.used_at().is_some(), "FR-092");
	assert_eq!(fx.client_count().await, 0);

	// FR-021/FR-022: client_credentials con método none
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	let body = merge(m2m_body(), json!({ "token_endpoint_auth_method": "none" }));
	assert_invalid_client_metadata(fx.register_with_token(TOKEN, &body).await);
	assert!(fx.token(TOKEN).await.used_at().is_some(), "FR-022");
}

// FR-011: un fallo de almacenamiento al consumir el token del intento
// fallido no lo consume y se informa del fallo
#[tokio::test]
async fn fr011_a_storage_failure_while_burning_the_token_leaves_it_unused() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	fx.store.fail_next_commit();
	let invalid = web_body_with(json!({ "subject_type": "pairwise" }));
	assert_unavailable(fx.register_with_token(TOKEN, &invalid).await);
	assert!(fx.token(TOKEN).await.used_at().is_none());
	assert_eq!(fx.audit_types().await, vec!["initial_access_token_issued"]);
}

// FR-011, FR-010: dos intentos fallidos simultáneos con el mismo token: el
// token se consume una sola vez y el otro recibe 401
#[tokio::test(flavor = "multi_thread")]
async fn fr011_fr010_two_simultaneous_failed_attempts_burn_the_token_once() {
	for _ in 0..20 {
		let fx = Fixture::new();
		fx.issue_token(TOKEN).await;
		let invalid = web_body_with(json!({ "subject_type": "pairwise" }));
		let barrier = Barrier::new(2);
		let handle = tokio::runtime::Handle::current();
		let results = thread::scope(|scope| {
			let handles: Vec<_> = (0..2)
				.map(|_| {
					let (fx, barrier, invalid) = (&fx, &barrier, &invalid);
					let handle = &handle;
					scope.spawn(move || {
						handle.block_on(async {
							barrier.wait();
							fx.register_with_token(TOKEN, invalid).await
						})
					})
				})
				.collect();
			handles
				.into_iter()
				.map(|handle| handle.join().expect("el hilo no debe entrar en pánico"))
				.collect::<Vec<_>>()
		});
		let unauthenticated = results
			.iter()
			.filter(|r| {
				matches!(
					r,
					Err(identity_provider::shared_kernel::DomainError::Unauthenticated { .. })
				)
			})
			.count();
		assert_eq!(unauthenticated, 1, "{results:?}");
		assert_eq!(
			fx.audit_types()
				.await
				.iter()
				.filter(|t| *t == "initial_access_token_used")
				.count(),
			1
		);
	}
}

// D-37: el token revocado mientras se consulta el jwks_uri se rechaza en la
// transacción final autoritativa
#[tokio::test]
async fn d37_a_token_revoked_while_fetching_the_jwks_is_rejected_by_the_final_transaction() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	// El administrador revoca por el handler real mientras se espera la red.
	let admin = fx.admin.clone();
	fx.jwks.set_on_fetch(move || {
		let admin = admin.clone();
		async move { admin.revoke_token(TOKEN).await }
	});
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_with_jwks_uri()).await);
	assert_eq!(fx.client_count().await, 0);
	assert_eq!(fx.jwks.fetch_count(), 1);
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// D-37: el límite alcanzado mientras se consulta el jwks_uri se vuelve a
// comprobar en la transacción final, sin consumir el token
#[tokio::test]
async fn d37_the_limit_is_rechecked_by_the_final_transaction_without_consuming_the_token() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	let store = fx.store.clone();
	let now = fx.clock.now();
	fx.jwks.set_on_fetch(move || {
		let store = store.clone();
		async move { seed_completed_registrations_in(&store, IP_A, &[now; 5]).await }
	});
	assert_rate_limited(fx.register_with_token(TOKEN, &m2m_with_jwks_uri()).await);
	assert_eq!(fx.client_count().await, 0);
	assert!(
		fx.token(TOKEN).await.used_at().is_none(),
		"429 no consume el token"
	);
}

// FR-006, FR-087, FR-088: eventos y auditoría de un registro con token
#[tokio::test]
async fn fr006_fr087_fr088_a_token_registration_audits_and_publishes_both_events() {
	let fx = Fixture::new();
	let token_id = fx.issue_token(TOKEN).await;
	let json = ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	let client_id = json["client_id"].as_str().unwrap();

	// Emisión del token, registro del cliente y uso del token.
	let audit = fx.audit().await;
	assert_eq!(audit.len(), 3);
	let registered = audit
		.iter()
		.find(|e| e.event_type == "client_registered")
		.unwrap();
	assert_eq!(registered.subject_id, client_id);
	assert_eq!(registered.actor_kind, "integrator");
	let used = audit
		.iter()
		.find(|e| e.event_type == "initial_access_token_used")
		.unwrap();
	assert_eq!(used.subject_id, token_id.as_str());
	assert_eq!(used.actor_kind, "integrator");

	let published = fx.publisher.published();
	assert_eq!(published.len(), 3);
	assert!(
		published
			.iter()
			.any(|e| matches!(e, DomainEvent::Client(ClientEvent::Registered { .. })))
	);
	assert!(published.iter().any(|e| matches!(
		e,
		DomainEvent::InitialAccessToken(InitialAccessTokenEvent::Used { .. })
	)));
}

// ---- US-009: límite por IP -------------------------------------------------------

async fn complete_registrations(fx: &Fixture, ip_addr: &str, minutes: &[i64]) {
	for at in minutes {
		fx.clock.set(ts(T0 + at * MIN));
		ok_json(fx.register_as(ip_addr, None, &web_body()).await);
	}
}

// FR-053, BR-005, D-9: el sexto registro de una IP en una hora recibe 429
#[tokio::test]
async fn fr053_br005_d9_the_sixth_registration_in_an_hour_is_limited() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30, 40]).await;
	fx.clock.set(ts(T0 + 45 * MIN));
	let retry_after = assert_rate_limited(fx.register_open(&web_body()).await);
	assert_eq!(
		retry_after,
		15 * 60,
		"el registro de las 10:00 sale a las 11:00"
	);
	assert_eq!(fx.client_count().await, 5);
}

// FR-053: el quinto registro de una IP en una hora se acepta
#[tokio::test]
async fn fr053_the_fifth_registration_in_an_hour_is_accepted() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30]).await;
	fx.clock.set(ts(T0 + 40 * MIN));
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-054, FR-053, BR-005: los registros con token completados cuentan
#[tokio::test]
async fn fr054_token_registrations_count_towards_the_limit() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20]).await;
	for (n, at) in [30, 40].into_iter().enumerate() {
		let value = format!("iat-count-{n}");
		fx.clock.set(ts(T0 + at * MIN));
		fx.issue_token(&value).await;
		ok_json(fx.register_with_token(&value, &m2m_body()).await);
	}
	fx.clock.set(ts(T0 + 45 * MIN));
	assert_rate_limited(fx.register_open(&web_body()).await);
	assert_eq!(fx.client_count().await, 5);
}

// FR-053, FR-054, D-15: con la IP limitada el registro con token recibe 429
// antes de mirar el token, que no se consume ni se consulta el jwks_uri
#[tokio::test]
async fn fr053_fr054_d15_a_limited_ip_gets_429_before_the_token_is_looked_at() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30, 40]).await;
	fx.clock.set(ts(T0 + 45 * MIN));
	fx.issue_token(TOKEN).await;
	assert_rate_limited(fx.register_with_token(TOKEN, &m2m_with_jwks_uri()).await);
	assert!(fx.token(TOKEN).await.used_at().is_none());
	assert_eq!(fx.jwks.fetch_count(), 0);
	assert_eq!(fx.client_count().await, 5);

	// Incluso con un token inexistente se responde 429, no 401.
	assert_rate_limited(fx.register_with_token("no-existe-123", &m2m_body()).await);
}

// FR-053: con la IP limitada tampoco se consume el token por una solicitud inválida
#[tokio::test]
async fn fr053_a_limited_ip_does_not_burn_the_token_even_with_invalid_metadata() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30, 40]).await;
	fx.clock.set(ts(T0 + 45 * MIN));
	fx.issue_token(TOKEN).await;
	let invalid = web_body_with(json!({ "subject_type": "pairwise" }));
	assert_rate_limited(fx.register_with_token(TOKEN, &invalid).await);
	assert!(fx.token(TOKEN).await.used_at().is_none());
}

// FR-053: los registros de más de una hora dejan de contar
#[tokio::test]
async fn fr053_registrations_older_than_an_hour_stop_counting() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30, 40]).await;
	fx.clock.set(ts(T0 + 65 * MIN));
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-053: el límite de una IP no afecta a otra
#[tokio::test]
async fn fr053_one_ips_limit_does_not_affect_another_ip() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 1, 2, 3, 4]).await;
	fx.clock.set(ts(T0 + 5 * MIN));
	assert_rate_limited(fx.register_open(&web_body()).await);
	assert!(fx.register_as(IP_B, None, &web_body()).await.is_ok());
}

// FR-053: los intentos rechazados no cuentan como registros completados
#[tokio::test]
async fn fr053_rejected_attempts_do_not_count() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 1, 2, 3]).await;
	for _ in 0..3 {
		let invalid = web_body_with(json!({ "redirect_uris": ["https://x.co/cb#frag"] }));
		assert_invalid_redirect_uri(fx.register_open(&invalid).await);
	}
	fx.clock.set(ts(T0 + 10 * MIN));
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-053: un fallo de almacenamiento tampoco cuenta como registro completado
#[tokio::test]
async fn fr053_a_storage_failure_does_not_count_as_a_completed_registration() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 1, 2, 3]).await;
	fx.store.fail_next_commit();
	assert_unavailable(fx.register_open(&web_body()).await);
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-053, D-9: el Retry-After nunca es cero
#[tokio::test]
async fn d9_retry_after_is_at_least_one_second() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 10, 20, 30, 40]).await;
	fx.clock.set(ts(T0 + 3600 - 1));
	assert_eq!(assert_rate_limited(fx.register_open(&web_body()).await), 1);
}

// BR-005: el límite es configurable (registro inyectado)
#[tokio::test]
async fn br005_the_limit_comes_from_the_configuration() {
	let config = RegistryConfig::new(REGISTRATION_ENDPOINT)
		.with_rate_limit(RegistrationRateLimit::new(2, 60));
	let fx = Fixture::with_config(config);
	assert!(fx.register_open(&web_body()).await.is_ok());
	assert!(fx.register_open(&web_body()).await.is_ok());
	assert_eq!(assert_rate_limited(fx.register_open(&web_body()).await), 60);
	fx.advance(61);
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-092: el jwks_uri no se consulta con un token inválido ni con la IP limitada
#[tokio::test]
async fn fr092_the_jwks_uri_is_never_fetched_before_the_token_and_the_limit_are_checked() {
	let fx = Fixture::new();
	let body = m2m_with_jwks_uri();
	assert_unauthenticated(fx.register_with_token("no-existe-123", &body).await);
	assert_eq!(fx.jwks.fetch_count(), 0, "token inexistente");

	fx.issue_token(TOKEN).await;
	fx.revoke_token(TOKEN).await;
	assert_unauthenticated(fx.register_with_token(TOKEN, &body).await);
	assert_eq!(fx.jwks.fetch_count(), 0, "token revocado");

	fx.issue_token("iat-expirado").await;
	fx.advance(DAY + 1);
	assert_unauthenticated(fx.register_with_token("iat-expirado", &body).await);
	assert_eq!(fx.jwks.fetch_count(), 0, "token expirado");
}

// FR-092: un registro abierto con jwks_uri sin initial access token se consulta
// solo tras pasar el límite
#[tokio::test]
async fn fr092_an_open_registration_over_the_limit_does_not_fetch_the_jwks_uri() {
	let fx = Fixture::new();
	complete_registrations(&fx, IP_A, &[0, 1, 2, 3, 4]).await;
	fx.clock.set(ts(T0 + 5 * MIN));
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	assert_rate_limited(fx.register_open(&body).await);
	assert_eq!(fx.jwks.fetch_count(), 0);
}
