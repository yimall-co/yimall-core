//! US-024: requisitos no funcionales de `identity-and-accounts` que se
//! prueban con el código (NFR-004, NFR-008, NFR-013 y los bordes HTTP de
//! BR-030 y BR-034). No repite lo que ya cubren las pruebas de cada historia:
//! TOTP cifrado (NFR-006) y códigos de respaldo solo como hash (NFR-005) están
//! en `identity_second_factors.rs`; las cabeceras y `no-store` en
//! `identity_http_foundation.rs`; la inmutabilidad en SQL, en
//! `identity_storage_contract`.
//!
//! No probados aquí (requieren entorno o análisis): NFR-001 y NFR-002
//! (rendimiento p95 bajo carga), NFR-003 (disponibilidad), NFR-007
//! (homogeneidad estadística de tiempos; solo se prueba la igualdad del
//! trabajo en `identity_credentials.rs`), NFR-009 a NFR-012 (pantallas),
//! NFR-014 (TLS, lo aplica `serve`) y NFR-015 (copias de seguridad).

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use backends::MemoryBackend;
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::application::ports::{Clock, PasswordHasher};
use identity_provider::identity_and_accounts::domain::{
	CandidatePassword, RequestContext, SecretText, TotpSecret, step_of,
};
use identity_provider::identity_and_accounts::infrastructure::{
	Argon2Settings, Argon2idPasswordHasher, IdentityAdapters, TOTP_KEY_VAR,
};
use identity_provider::identity_and_accounts::interface::http::build_router;
use tower::ServiceExt;

const KEY_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

// NFR-004: 100 % de las contraseñas con Argon2id de al menos 19 MiB, 2
// iteraciones y paralelismo 1
#[tokio::test]
async fn passwords_are_stored_as_argon2id_with_the_minimum_parameters() {
	let hasher = Argon2idPasswordHasher::new(Argon2Settings::default());
	let hash = hasher
		.hash(&CandidatePassword::for_verification(PASSWORD))
		.await
		.unwrap();
	assert!(
		hash.as_phc().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
		"{}",
		hash.as_phc()
			.split('$')
			.take(4)
			.collect::<Vec<_>>()
			.join("$")
	);
	// Y por debajo del mínimo la configuración se rechaza.
	assert!(Argon2Settings::new(19 * 1024 - 1, 2, 1).is_err());
	assert!(Argon2Settings::new(19 * 1024, 1, 1).is_err());
}

// NFR-008: en un recorrido completo (alta, verificación, contraseña, TOTP y
// códigos de respaldo) ni la auditoría ni lo publicado contienen contraseñas,
// códigos, secretos ni datos de perfil
#[tokio::test]
async fn no_secret_or_profile_data_reaches_the_audit_or_the_outbox() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	let adapters = h
		.adapters
		.clone()
		.with_totp_key_from_lookup(|name| (name == TOTP_KEY_VAR).then(|| KEY_B64.to_owned()))
		.unwrap();
	let ctx = RequestContext::none().with_user_agent("Prueba/1.0");

	let accepted = h
		.register("ana@yimall.co", Some("Anita"), "203.0.113.7")
		.await
		.unwrap();
	let mail_code = h.last_code("ana@yimall.co");
	h.verify_email
		.execute_with_context(Some(&accepted.browser_token), &mail_code, &ctx)
		.await
		.unwrap();
	let id = h.account("ana@yimall.co").await.unwrap().id().clone();
	h.credentials
		.execute_with_context("ana@yimall.co", &SecretText::new(PASSWORD), &ctx)
		.await
		.unwrap();
	let enrollment = adapters.enroll_totp().execute(&id).await.unwrap();
	let totp = TotpSecret::from_base32(enrollment.secret.expose()).unwrap();
	adapters
		.confirm_totp()
		.execute_with_context(&id, &totp.code_at_step(step_of(h.clock.now())), &ctx)
		.await
		.unwrap();
	let codes = adapters
		.generate_backup_codes()
		.execute_with_context(&id, &ctx)
		.await
		.unwrap();

	let mut haystack = String::new();
	for event in h
		.adapters
		.audit_queries
		.search(&Default::default(), 1)
		.await
		.unwrap()
		.events
	{
		haystack.push_str(&format!("{event:?}"));
	}
	for pending in h.adapters.outbox.pending().await.unwrap() {
		haystack.push_str(&pending.message.payload.to_string());
		haystack.push_str(&format!("{pending:?}"));
	}
	assert!(haystack.len() > 100, "se auditó algo");
	let mut forbidden = vec![
		PASSWORD.to_owned(),
		mail_code,
		enrollment.secret.expose().to_owned(),
		"ana@yimall.co".to_owned(),
		"Anita".to_owned(),
		"Gómez".to_owned(),
		"argon2".to_owned(),
		accepted.browser_token.expose().to_owned(),
	];
	forbidden.extend(codes.iter().map(|c| c.expose().to_owned()));
	for value in forbidden {
		assert!(!haystack.contains(&value), "aparece {value:?}");
	}
}

// NFR-008: el Debug del contexto de la petición no muestra el navegador
// completo ni nada que no sea redactado
#[test]
fn the_request_context_debug_is_redacted() {
	let ctx = RequestContext::none().with_user_agent("Secreto/9.9 (cookie=abc)");
	assert!(!format!("{ctx:?}").contains("Secreto"));
}

// NFR-013: la API no ofrece cómo modificar o borrar la auditoría
#[tokio::test]
async fn the_http_api_cannot_change_or_delete_audit_events() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(
		backend.adapters().with_admin_token(Some("t0k3n-de-prueba")),
		backend.uow(),
	);
	let router = build_router(h.adapters.http_state());
	for method in [Method::PUT, Method::PATCH, Method::DELETE, Method::POST] {
		let response = router
			.clone()
			.oneshot(
				Request::builder()
					.method(method.clone())
					.uri("/admin/accounts/audit-events")
					.header(header::AUTHORIZATION, "Bearer t0k3n-de-prueba")
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(
			response.status(),
			StatusCode::METHOD_NOT_ALLOWED,
			"{method}"
		);
	}
	for uri in ["/admin/accounts/audit-events/1", "/admin/audit-events"] {
		let response = router
			.clone()
			.oneshot(
				Request::builder()
					.method(Method::DELETE)
					.uri(uri)
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
	}
}

// BR-034 / límite de cuerpo: un cuerpo mayor se rechaza (413) con las
// cabeceras comunes y sin tocar el almacenamiento
#[tokio::test]
async fn an_oversized_body_is_rejected_with_the_common_headers() {
	let backend = MemoryBackend::new();
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	let mut state = h.adapters.http_state();
	state.max_body_bytes = 256;
	let router = build_router(state);
	let mut request = Request::builder()
		.method(Method::POST)
		.uri("/accounts/register")
		.header(header::CONTENT_TYPE, "application/json")
		.body(Body::from(format!(
			"{{\"email\":\"{}\"}}",
			"a".repeat(1024)
		)))
		.unwrap();
	request.extensions_mut().insert(ConnectInfo(
		"203.0.113.7:1".parse::<std::net::SocketAddr>().unwrap(),
	));
	let response = router.oneshot(request).await.unwrap();
	assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
	assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		response.headers()[header::X_CONTENT_TYPE_OPTIONS],
		"nosniff"
	);
	let _ = response.into_body().collect().await;
	assert!(h.account("a@yimall.co").await.is_none());
	assert!(h.adapters.outbox.pending().await.unwrap().is_empty());
}

// BR-025: sin outbox ni auditoría configurados, los adaptadores por omisión
// fallan cerrado (no inventan un almacén)
#[tokio::test]
async fn unconfigured_audit_storage_fails_closed() {
	let adapters = IdentityAdapters::with_unit_of_work(MemoryBackend::new().uow());
	assert!(
		adapters
			.audit_queries
			.search(&Default::default(), 1)
			.await
			.is_err()
	);
	assert!(adapters.outbox.pending().await.is_err());
}
