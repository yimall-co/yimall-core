//! API de administración de `key-management` (US-008, US-009, US-010) sobre
//! el router y el composition root reales con almacenamiento en memoria:
//! autenticación (FR-036, FR-039), rotación manual (FR-015, FR-016), revocación
//! (FR-017..FR-020), consultas (FR-034, FR-035), errores de BR-014 y
//! cabeceras comunes (FR-043). Usa un generador sintético y rápido: no
//! firma nada.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http_body_util::BodyExt;
use identity_provider::app::{Adapters, KeyManagement, KeyManagementAdapters, build_app_with_keys};
use identity_provider::key_management::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity, GeneratedKeyPair, KeyGenerationError,
	KeyGenerator,
};
use identity_provider::key_management::domain::{
	AdministratorId, Algorithm, PrivateKeyDer, PublicJwk,
};
use identity_provider::key_management::infrastructure::config::{
	ISSUER_VAR, KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::key_management::interface::http::build_router;
use serde_json::Value;
use tower::ServiceExt;

const ISSUER: &str = "https://idp.yimall.co";
const STATIC_TOKEN: &str = "token-de-administracion-0123456789";

/// Generador sintético: JWK válidos, distintos en cada llamada.
struct FastGenerator(AtomicU8);

#[async_trait]
impl KeyGenerator for FastGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		let seed = self.0.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
		let jwk = match algorithm {
			Algorithm::Rs256 | Algorithm::RsaOaep | Algorithm::RsaOaep256 => {
				let mut n = vec![seed; 256];
				n[0] = 0xC1;
				n[1] = u8::try_from(algorithm as usize).unwrap_or(0) + 1;
				PublicJwk::rsa(&n, &[1, 0, 1]).map_err(|_| KeyGenerationError)?
			}
			Algorithm::Es256 => PublicJwk::ec_p256(&[seed; 32], &[seed.wrapping_add(1); 32])
				.map_err(|_| KeyGenerationError)?,
			Algorithm::EdDsa => {
				PublicJwk::okp_ed25519(&[seed; 32]).map_err(|_| KeyGenerationError)?
			}
		};
		Ok(GeneratedKeyPair {
			public_jwk: jwk,
			private_key: PrivateKeyDer::new(vec![seed; 48]).map_err(|_| KeyGenerationError)?,
		})
	}
}

/// Autenticador guionado por el valor del token: `admin`, `forbidden`,
/// `mfa`; todo lo demás, sin autenticar.
struct ScriptedAuth;

#[async_trait::async_trait]
impl AdminAuthenticator for ScriptedAuth {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		match authorization {
			Some("Bearer admin") => Ok(AdminIdentity::new(
				AdministratorId::parse("admin-42").expect("id"),
			)),
			Some("Bearer forbidden") => Err(AdminAuthError::Forbidden),
			Some("Bearer mfa") => Err(AdminAuthError::InsufficientUserAuthentication),
			_ => Err(AdminAuthError::Unauthenticated),
		}
	}
}

fn key_config(master: Option<[u8; 32]>) -> KeyManagementConfig {
	KeyManagementConfig::from_lookup(move |name| match name {
		n if n == MASTER_KEY_VAR => master.map(|key| STANDARD.encode(key)),
		n if n == ISSUER_VAR => Some(ISSUER.to_owned()),
		_ => None,
	})
}

fn adapters(master: Option<[u8; 32]>) -> KeyManagementAdapters {
	let mut adapters = KeyManagementAdapters::in_memory(&key_config(master));
	adapters.generator = Arc::new(FastGenerator(AtomicU8::new(0)));
	adapters
}

async fn app_with(adapters: KeyManagementAdapters) -> Router {
	let km = KeyManagement::start(adapters).await.expect("arranque");
	build_router(km.http_state(ISSUER, vec![], 1024))
}

/// La aplicación con el autenticador guionado.
async fn app() -> Router {
	let mut adapters = adapters(Some([7; 32]));
	adapters.admin_authenticator = Arc::new(ScriptedAuth);
	app_with(adapters).await
}

struct Response {
	status: StatusCode,
	headers: axum::http::HeaderMap,
	body: Value,
	raw: String,
}

async fn send(app: &Router, method: &str, path: &str, token: Option<&str>) -> Response {
	let mut builder = Request::builder().method(method).uri(path);
	if let Some(token) = token {
		builder = builder.header("authorization", format!("Bearer {token}"));
	}
	let response = app
		.clone()
		.oneshot(builder.body(Body::empty()).expect("solicitud"))
		.await
		.expect("respuesta");
	let (parts, body) = response.into_parts();
	let bytes = body.collect().await.expect("cuerpo").to_bytes();
	Response {
		status: parts.status,
		headers: parts.headers,
		body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
		raw: String::from_utf8_lossy(&bytes).into_owned(),
	}
}

fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
	response.headers.get(name).and_then(|v| v.to_str().ok())
}

async fn keys(app: &Router) -> Vec<Value> {
	let response = send(app, "GET", "/admin/keys", Some("admin")).await;
	assert_eq!(response.status, StatusCode::OK);
	response.body["keys"].as_array().expect("claves").clone()
}

fn kid_of(keys: &[Value], alg: &str, status: &str) -> String {
	keys.iter()
		.find(|key| key["alg"] == alg && key["status"] == status)
		.and_then(|key| key["kid"].as_str())
		.expect("clave")
		.to_owned()
}

const ROUTES: [(&str, &str); 4] = [
	("GET", "/admin/keys"),
	("POST", "/admin/keys/rotate/RS256"),
	(
		"POST",
		"/admin/keys/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA/revoke",
	),
	("GET", "/admin/key-events"),
];

// FR-036 / BR-014: sin autenticar, 401 `unauthenticated` en todas las rutas,
// y no cambia ninguna clave
#[tokio::test(flavor = "multi_thread")]
async fn fr036_unauthenticated_requests_get_401_and_change_nothing() {
	let app = app().await;
	let before = keys(&app).await;
	for (method, path) in ROUTES {
		for token in [None, Some("otro")] {
			let response = send(&app, method, path, token).await;
			assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{method} {path}");
			assert_eq!(response.body["error"], "unauthenticated");
			assert!(response.body["error_description"].is_string());
			assert_eq!(header(&response, "www-authenticate"), Some("Bearer"));
		}
	}
	assert_eq!(keys(&app).await, before);
}

// FR-036 / BR-014: autenticado pero no administrador, 403 `forbidden`
#[tokio::test(flavor = "multi_thread")]
async fn fr036_a_non_administrator_gets_403() {
	let app = app().await;
	let before = keys(&app).await;
	for (method, path) in ROUTES {
		let response = send(&app, method, path, Some("forbidden")).await;
		assert_eq!(response.status, StatusCode::FORBIDDEN, "{method} {path}");
		assert_eq!(response.body["error"], "forbidden");
	}
	assert_eq!(keys(&app).await, before);
}

// FR-039 / BR-014: administrador sin mfa, 401 `insufficient_user_authentication`
// con `WWW-Authenticate` (RFC 9470), sin ejecutar la operación ni devolver datos
#[tokio::test(flavor = "multi_thread")]
async fn fr039_an_administrator_without_mfa_gets_401_with_the_acr_challenge() {
	let app = app().await;
	let before = keys(&app).await;
	for (method, path) in ROUTES {
		let response = send(&app, method, path, Some("mfa")).await;
		assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{method} {path}");
		assert_eq!(response.body["error"], "insufficient_user_authentication");
		let challenge = header(&response, "www-authenticate").expect("WWW-Authenticate");
		assert!(
			challenge.contains("insufficient_user_authentication"),
			"{challenge}"
		);
		assert!(challenge.contains(r#"acr_values="mfa""#), "{challenge}");
		assert!(response.body.get("keys").is_none() && response.body.get("events").is_none());
	}
	assert_eq!(keys(&app).await, before);
}

// Decisión 7: el adaptador provisional del token estático autentica con
// `IDP_ADMIN_TOKEN`; sin token configurado la API está cerrada
#[tokio::test(flavor = "multi_thread")]
async fn decision7_the_static_token_adapter_opens_the_api_and_is_closed_without_a_token() {
	let open = app_with(adapters(Some([7; 32])).with_admin_token(Some(STATIC_TOKEN))).await;
	assert_eq!(
		send(&open, "GET", "/admin/keys", Some(STATIC_TOKEN))
			.await
			.status,
		StatusCode::OK
	);
	assert_eq!(
		send(&open, "GET", "/admin/keys", Some("otro")).await.status,
		StatusCode::UNAUTHORIZED
	);
	for adapters in [
		adapters(Some([7; 32])),
		adapters(Some([7; 32])).with_admin_token(None),
		adapters(Some([7; 32])).with_admin_token(Some("")),
	] {
		let closed = app_with(adapters).await;
		for token in [None, Some(STATIC_TOKEN), Some("")] {
			assert_eq!(
				send(&closed, "GET", "/admin/keys", token).await.status,
				StatusCode::UNAUTHORIZED
			);
		}
	}
}

// FR-034 / US-010: cada clave con kid, alg, use, estado y fechas; nunca
// material privado ni la parte pública
#[tokio::test(flavor = "multi_thread")]
async fn fr034_the_key_list_has_metadata_and_never_private_material() {
	let app = app().await;
	let response = send(&app, "GET", "/admin/keys", Some("admin")).await;
	assert_eq!(response.status, StatusCode::OK);
	let list = response.body["keys"].as_array().unwrap();
	assert_eq!(list.len(), 5);
	for key in list {
		for field in [
			"kid",
			"alg",
			"use",
			"status",
			"generated_at",
			"activated_at",
		] {
			assert!(key.get(field).is_some(), "{field}: {key}");
		}
		assert_eq!(key["status"], "active");
		assert_eq!(
			key["use"],
			if key["alg"].as_str().unwrap().starts_with("RSA-") {
				"enc"
			} else {
				"sig"
			}
		);
		for forbidden in [
			"public_jwk",
			"private",
			"d",
			"p",
			"q",
			"n",
			"e",
			"x",
			"y",
			"k",
			"ciphertext",
			"nonce",
		] {
			assert!(key.get(forbidden).is_none(), "{forbidden}");
		}
	}
	assert!(!response.raw.to_lowercase().contains("private"));
	assert!(!response.raw.contains("ciphertext"));
}

// FR-015 / US-008: la rotación manual publica la siguiente
#[tokio::test(flavor = "multi_thread")]
async fn fr015_a_manual_rotation_publishes_the_next_key() {
	let app = app().await;
	let before = keys(&app).await;
	let old = kid_of(&before, "EdDSA", "active");
	let response = send(&app, "POST", "/admin/keys/rotate/EdDSA", Some("admin")).await;
	assert_eq!(response.status, StatusCode::CREATED);
	let next = &response.body["key"];
	assert_eq!(next["alg"], "EdDSA");
	assert_eq!(next["status"], "next");
	assert!(next.get("published_at").is_some());
	let after = keys(&app).await;
	assert_eq!(after.len(), before.len() + 1);
	assert_eq!(kid_of(&after, "EdDSA", "active"), old);
	assert_eq!(
		kid_of(&after, "EdDSA", "next"),
		next["kid"].as_str().unwrap()
	);
}

// FR-016 / BR-014: con una rotación en curso, 409 `rotation_in_progress`
#[tokio::test(flavor = "multi_thread")]
async fn fr016_a_second_rotation_is_a_409() {
	let app = app().await;
	assert_eq!(
		send(&app, "POST", "/admin/keys/rotate/RS256", Some("admin"))
			.await
			.status,
		StatusCode::CREATED
	);
	let before = keys(&app).await;
	let response = send(&app, "POST", "/admin/keys/rotate/RS256", Some("admin")).await;
	assert_eq!(response.status, StatusCode::CONFLICT);
	assert_eq!(response.body["error"], "rotation_in_progress");
	assert_eq!(keys(&app).await, before);
}

// FR-020 / BR-014: algoritmo no admitido, 400 `unsupported_algorithm`; también
// un segmento que choca con otra ruta
#[tokio::test(flavor = "multi_thread")]
async fn fr020_an_unsupported_algorithm_is_a_400() {
	let app = app().await;
	let before = keys(&app).await;
	for alg in ["PS256", "none", "rs256", "revoke", "HS256"] {
		let response = send(
			&app,
			"POST",
			&format!("/admin/keys/rotate/{alg}"),
			Some("admin"),
		)
		.await;
		assert_eq!(response.status, StatusCode::BAD_REQUEST, "{alg}");
		assert_eq!(response.body["error"], "unsupported_algorithm");
	}
	assert_eq!(keys(&app).await, before);
}

// FR-017 / BR-008 / US-009: revocar la activa
#[tokio::test(flavor = "multi_thread")]
async fn fr017_revoking_the_active_key_replaces_it() {
	let app = app().await;
	send(&app, "POST", "/admin/keys/rotate/RS256", Some("admin")).await;
	let before = keys(&app).await;
	let active = kid_of(&before, "RS256", "active");
	let next = kid_of(&before, "RS256", "next");
	let response = send(
		&app,
		"POST",
		&format!("/admin/keys/{active}/revoke"),
		Some("admin"),
	)
	.await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(response.body["revoked"]["kid"], active.as_str());
	assert_eq!(response.body["revoked"]["status"], "revoked");
	assert!(response.body["revoked"].get("revoked_at").is_some());
	assert_eq!(response.body["discarded"]["kid"], next.as_str());
	assert_eq!(response.body["discarded"]["status"], "discarded");
	assert_eq!(response.body["replacement"]["status"], "active");
	let after = keys(&app).await;
	assert_eq!(
		kid_of(&after, "RS256", "active"),
		response.body["replacement"]["kid"].as_str().unwrap()
	);
	assert!(
		after
			.iter()
			.all(|k| k["kid"] != active.as_str() || k["status"] == "revoked")
	);
}

// FR-018 y FR-019: retirada y siguiente
#[tokio::test(flavor = "multi_thread")]
async fn fr019_revoking_the_next_key_publishes_another() {
	let app = app().await;
	send(&app, "POST", "/admin/keys/rotate/ES256", Some("admin")).await;
	let before = keys(&app).await;
	let next = kid_of(&before, "ES256", "next");
	let active = kid_of(&before, "ES256", "active");
	let response = send(
		&app,
		"POST",
		&format!("/admin/keys/{next}/revoke"),
		Some("admin"),
	)
	.await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(response.body["replacement"]["status"], "next");
	assert!(response.body.get("discarded").is_none());
	let after = keys(&app).await;
	assert_eq!(kid_of(&after, "ES256", "active"), active);
	assert_ne!(kid_of(&after, "ES256", "next"), next);
}

// FR-020 / BR-014: 404 y 409
#[tokio::test(flavor = "multi_thread")]
async fn fr020_unknown_and_non_revocable_keys_are_404_and_409() {
	let app = app().await;
	let active = kid_of(&keys(&app).await, "RS256", "active");
	let path = format!("/admin/keys/{active}/revoke");
	assert_eq!(
		send(&app, "POST", &path, Some("admin")).await.status,
		StatusCode::OK
	);
	let before = keys(&app).await;
	// ya revocada
	let again = send(&app, "POST", &path, Some("admin")).await;
	assert_eq!(again.status, StatusCode::CONFLICT);
	assert_eq!(again.body["error"], "key_not_revocable");
	// inexistente y mal formado
	for kid in ["A".repeat(43), "desconocido".to_owned()] {
		let response = send(
			&app,
			"POST",
			&format!("/admin/keys/{kid}/revoke"),
			Some("admin"),
		)
		.await;
		assert_eq!(response.status, StatusCode::NOT_FOUND, "{kid}");
		assert_eq!(response.body["error"], "not_found");
	}
	assert_eq!(keys(&app).await, before);
}

// FR-035 / FR-037 / US-010: los eventos, con actor
#[tokio::test(flavor = "multi_thread")]
async fn fr035_the_audit_events_carry_type_kid_alg_date_and_actor() {
	let app = app().await;
	let active = kid_of(&keys(&app).await, "RS256", "active");
	send(
		&app,
		"POST",
		&format!("/admin/keys/{active}/revoke"),
		Some("admin"),
	)
	.await;
	let response = send(&app, "GET", "/admin/key-events", Some("admin")).await;
	assert_eq!(response.status, StatusCode::OK);
	let events = response.body["events"].as_array().unwrap();
	for event in events {
		for field in ["event_type", "kid", "alg", "occurred_at", "actor_kind"] {
			assert!(event.get(field).is_some(), "{field}: {event}");
		}
	}
	// el arranque lo hizo el programador; la revocación, el administrador
	assert_eq!(events[0]["actor_kind"], "rotation_scheduler");
	assert!(events[0].get("administrator_id").is_none());
	let revocation = events
		.iter()
		.find(|e| e["event_type"] == "key_revoked")
		.expect("evento de revocación");
	assert_eq!(revocation["kid"], active.as_str());
	assert_eq!(revocation["alg"], "RS256");
	assert_eq!(revocation["actor_kind"], "administrator");
	assert_eq!(revocation["administrator_id"], "admin-42");
	assert!(!response.raw.to_lowercase().contains("private"));
}

// FR-043 / BR-017: cabeceras comunes en todas las respuestas de la API, sin
// caché; el JWKS conserva su `max-age`
#[tokio::test(flavor = "multi_thread")]
async fn fr043_every_admin_response_carries_the_common_headers_and_is_not_cached() {
	let app = app().await;
	let cases = [
		("GET", "/admin/keys", Some("admin")),
		("GET", "/admin/key-events", Some("admin")),
		("POST", "/admin/keys/rotate/RS256", Some("admin")),
		("POST", "/admin/keys/rotate/RS256", Some("admin")),
		("POST", "/admin/keys/rotate/PS256", Some("admin")),
		("POST", "/admin/keys/desconocido/revoke", Some("admin")),
		("GET", "/admin/keys", None),
		("GET", "/admin/keys", Some("forbidden")),
		("GET", "/admin/keys", Some("mfa")),
	];
	for (method, path, token) in cases {
		let response = send(&app, method, path, token).await;
		let label = format!("{method} {path} {token:?} -> {}", response.status);
		assert_eq!(
			header(&response, "strict-transport-security"),
			Some("max-age=31536000; includeSubDomains"),
			"{label}"
		);
		assert_eq!(
			header(&response, "x-content-type-options"),
			Some("nosniff"),
			"{label}"
		);
		assert_eq!(
			header(&response, "referrer-policy"),
			Some("no-referrer"),
			"{label}"
		);
		assert_eq!(
			header(&response, "content-security-policy"),
			Some("frame-ancestors 'none'"),
			"{label}"
		);
		assert_eq!(
			header(&response, "cache-control"),
			Some("no-store"),
			"{label}"
		);
	}
	let jwks = send(&app, "GET", "/jwks.json", None).await;
	assert_eq!(header(&jwks, "cache-control"), Some("max-age=3600"));
}

// Método equivocado: 405 con las cabeceras comunes y sin ejecutar nada
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_method_is_a_405_and_changes_nothing() {
	let app = app().await;
	let before = keys(&app).await;
	for (method, path) in [
		("GET", "/admin/keys/rotate/RS256"),
		("POST", "/admin/keys"),
		("DELETE", "/admin/keys/rotate/RS256"),
		("POST", "/admin/key-events"),
	] {
		let response = send(&app, method, path, Some("admin")).await;
		assert_eq!(
			response.status,
			StatusCode::METHOD_NOT_ALLOWED,
			"{method} {path}"
		);
		assert_eq!(header(&response, "x-content-type-options"), Some("nosniff"));
	}
	assert_eq!(keys(&app).await, before);
}

// FR-033: en modo degradado se consulta, pero no se rota ni se repone
#[tokio::test(flavor = "multi_thread")]
async fn fr033_in_degraded_mode_queries_work_and_rotation_is_unavailable() {
	// primero se guardan claves con una clave maestra; luego arranca otra
	let store = identity_provider::key_management::infrastructure::memory::InMemoryStore::new();
	let seed = |master: Option<[u8; 32]>| {
		let mut adapters = adapters(master);
		adapters.unit_of_work = Arc::new(store.clone());
		adapters.queries = Arc::new(store.clone());
		adapters.material = Arc::new(store.clone());
		adapters.admin_authenticator = Arc::new(ScriptedAuth);
		adapters
	};
	let first = app_with(seed(Some([1; 32]))).await;
	let before = keys(&first).await;
	let degraded = app_with(seed(Some([2; 32]))).await;
	assert_eq!(keys(&degraded).await, before);
	let rotation = send(&degraded, "POST", "/admin/keys/rotate/RS256", Some("admin")).await;
	assert_eq!(rotation.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(rotation.body["error"], "temporarily_unavailable");
	let active = kid_of(&before, "RS256", "active");
	let revoke = send(
		&degraded,
		"POST",
		&format!("/admin/keys/{active}/revoke"),
		Some("admin"),
	)
	.await;
	assert_eq!(revoke.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(keys(&degraded).await, before);
}

// El router completo: las rutas de key-management conviven con las de
// client-registry (`/admin/clients`, …) y el token estático sirve a ambas
#[tokio::test(flavor = "multi_thread")]
async fn the_full_app_serves_key_and_client_administration_side_by_side() {
	let km = KeyManagement::start(adapters(Some([7; 32])).with_admin_token(Some(STATIC_TOKEN)))
		.await
		.unwrap();
	let config = common::http::app_config(64 * 1024);
	let app = build_app_with_keys(&config, Adapters::in_memory(&config), &km, ISSUER);
	let response = send(&app, "GET", "/admin/keys", Some(STATIC_TOKEN)).await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(response.body["keys"].as_array().unwrap().len(), 5);
	assert_eq!(
		send(&app, "GET", "/admin/keys", None).await.status,
		StatusCode::UNAUTHORIZED
	);
	// client-registry sigue en su ruta
	assert_eq!(
		send(&app, "GET", "/admin/clients", None).await.status,
		StatusCode::UNAUTHORIZED
	);
}
