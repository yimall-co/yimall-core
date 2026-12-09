//! Rotación automática de punta a punta sobre `KeyManagement` (memoria): el
//! programador, el JWKS publicado y la firma real con EdDSA, con un reloj
//! manual. Cubre NFR-006 (un verificador con el JWKS en caché no falla tras la
//! rotación), FR-008/FR-009 en el JWKS y el arranque y apagado de la tarea.
//! Las claves RSA son sintéticas para no pagar su generación real.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64};
use http_body_util::BodyExt;
use identity_provider::app::{KeyManagement, KeyManagementAdapters};
use identity_provider::key_management::application::ports::{
	GeneratedKeyPair, KeyGenerationError, KeyGenerator,
};
use identity_provider::key_management::application::{RotationActionKind, SignRequest};
use identity_provider::key_management::domain::{Algorithm, PrivateKeyDer, PublicJwk};
use identity_provider::key_management::infrastructure::config::{
	ISSUER_VAR, KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::key_management::infrastructure::crypto::RustCryptoKeyGenerator;
use identity_provider::key_management::infrastructure::memory::ManualClock;
use identity_provider::key_management::interface::http::build_router;
use identity_provider::shared_kernel::Timestamp;
use serde_json::Value;
use tower::ServiceExt;

const ISSUER: &str = "https://idp.yimall.co";
const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
const T0: i64 = 1_800_000_000;

/// EdDSA y ES256 reales (firman y verifican); el resto, sintético y rápido.
struct MixedGenerator(AtomicU8);

#[async_trait]
impl KeyGenerator for MixedGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		if matches!(algorithm, Algorithm::EdDsa | Algorithm::Es256) {
			return RustCryptoKeyGenerator.generate(algorithm).await;
		}
		let seed = self.0.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
		let mut n = vec![seed; 256];
		n[0] = 0xC1;
		n[1] = u8::try_from(algorithm as usize).unwrap_or(0) + 1;
		Ok(GeneratedKeyPair {
			public_jwk: PublicJwk::rsa(&n, &[1, 0, 1]).map_err(|_| KeyGenerationError)?,
			private_key: PrivateKeyDer::new(vec![seed; 48]).map_err(|_| KeyGenerationError)?,
		})
	}
}

fn key_config(master: Option<[u8; 32]>) -> KeyManagementConfig {
	KeyManagementConfig::from_lookup(move |name| match name {
		n if n == MASTER_KEY_VAR => master.map(|key| STANDARD.encode(key)),
		n if n == ISSUER_VAR => Some(ISSUER.to_owned()),
		_ => None,
	})
}

async fn started(master: Option<[u8; 32]>) -> (KeyManagement, Arc<ManualClock>, Router) {
	let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
	let mut adapters = KeyManagementAdapters::in_memory(&key_config(master));
	adapters.generator = Arc::new(MixedGenerator(AtomicU8::new(0)));
	adapters.clock = clock.clone();
	let km = KeyManagement::start(adapters).await.expect("arranque");
	let router = build_router(km.http_state(ISSUER, vec![], 1024));
	(km, clock, router)
}

fn at(clock: &ManualClock, secs_after_t0: i64) {
	clock.set(Timestamp::from_epoch_secs(T0 + secs_after_t0));
}

async fn jwks(app: &Router) -> Value {
	let response = app
		.clone()
		.oneshot(
			Request::builder()
				.uri("/jwks.json")
				.body(Body::empty())
				.expect("solicitud"),
		)
		.await
		.expect("respuesta");
	let bytes = response
		.into_body()
		.collect()
		.await
		.expect("cuerpo")
		.to_bytes();
	serde_json::from_slice(&bytes).expect("JWKS")
}

fn kids(jwks: &Value, alg: &str) -> Vec<String> {
	jwks["keys"]
		.as_array()
		.expect("keys")
		.iter()
		.filter(|key| key["alg"] == alg)
		.map(|key| key["kid"].as_str().expect("kid").to_owned())
		.collect()
}

fn kid_of_jws(jws: &str) -> String {
	let header: Value = serde_json::from_slice(
		&B64.decode(jws.split('.').next().expect("cabecera"))
			.unwrap(),
	)
	.unwrap();
	header["kid"].as_str().expect("kid").to_owned()
}

/// Verifica un JWS EdDSA con el JWKS dado (el que el verificador tenga).
fn verifies_with(jws: &str, jwks: &Value) -> bool {
	let parts: Vec<&str> = jws.split('.').collect();
	let kid = kid_of_jws(jws);
	let Some(jwk) = jwks["keys"]
		.as_array()
		.unwrap()
		.iter()
		.find(|key| key["kid"] == kid.as_str())
	else {
		return false;
	};
	let x = B64.decode(jwk["x"].as_str().unwrap()).unwrap();
	let key = ed25519_dalek::VerifyingKey::from_bytes(&x.try_into().unwrap()).unwrap();
	let signature = ed25519_dalek::Signature::from_slice(&B64.decode(parts[2]).unwrap()).unwrap();
	let input = format!("{}.{}", parts[0], parts[1]);
	ed25519_dalek::Verifier::verify(&key, input.as_bytes(), &signature).is_ok()
}

async fn sign(km: &KeyManagement) -> String {
	km.signer
		.sign(SignRequest {
			algorithm: "EdDSA",
			payload: br#"{"sub":"u-1"}"#,
			typ: None,
		})
		.await
		.expect("firma")
}

// US-006 / NFR-006: el verificador que refrescó el JWKS 1 hora antes de la
// activación (día 89 + 23 h) verifica con su caché los tokens de la clave
// nueva y los de la anterior; la anterior sale del JWKS al expirar
#[tokio::test(flavor = "multi_thread")]
async fn nfr006_a_cached_jwks_verifies_tokens_across_an_automatic_rotation() {
	let (km, clock, app) = started(Some([7; 32])).await;
	let scheduler = km.rotation_scheduler();
	let old = kid_of_jws(&sign(&km).await);
	let token_before = sign(&km).await;

	// día 89: la siguiente se publica en el JWKS (FR-006)
	at(&clock, 89 * DAY);
	let report = scheduler.tick().await;
	assert!(
		report
			.actions
			.iter()
			.any(|a| a.algorithm == Algorithm::EdDsa && a.kind == RotationActionKind::PrePublished)
	);
	assert_eq!(kids(&jwks(&app).await, "EdDSA").len(), 2);
	assert_eq!(kid_of_jws(&sign(&km).await), old, "aún firma la anterior");

	// el verificador refresca su caché 1 hora antes de la activación
	at(&clock, 89 * DAY + 23 * HOUR);
	scheduler.tick().await;
	let cached = jwks(&app).await;

	// día 90: la siguiente es la activa y la anterior queda retirada (FR-007)
	at(&clock, 90 * DAY);
	scheduler.tick().await;
	let token_after = sign(&km).await;
	let new = kid_of_jws(&token_after);
	assert_ne!(new, old);
	assert!(
		verifies_with(&token_after, &cached),
		"NFR-006: la nueva ya estaba en la caché"
	);
	assert!(
		verifies_with(&token_before, &cached),
		"la anterior sigue verificándose"
	);
	// FR-008: la retirada sigue publicada y no firma
	let fresh = jwks(&app).await;
	assert!(kids(&fresh, "EdDSA").contains(&old));
	assert!(verifies_with(&token_before, &fresh));

	// FR-009: a las 24 h 15 min de retirada expira y sale del JWKS
	at(&clock, 90 * DAY + DAY + 15 * 60 - 1);
	scheduler.tick().await;
	assert!(kids(&jwks(&app).await, "EdDSA").contains(&old));
	at(&clock, 90 * DAY + DAY + 15 * 60);
	scheduler.tick().await;
	let after = jwks(&app).await;
	assert_eq!(kids(&after, "EdDSA"), [new]);
	assert!(!verifies_with(&token_before, &after));
}

// Decisión 6: la tarea de la instancia sondea por sí sola (intervalo
// inyectable) y se apaga de forma ordenada
#[tokio::test(flavor = "multi_thread")]
async fn decision6_the_spawned_task_rotates_by_itself_and_shuts_down() {
	let (km, clock, app) = started(Some([7; 32])).await;
	at(&clock, 89 * DAY);
	let handle = km
		.spawn_rotation_scheduler(Duration::from_millis(10))
		.expect("tarea");
	let deadline = Instant::now() + Duration::from_secs(10);
	while kids(&jwks(&app).await, "EdDSA").len() < 2 {
		assert!(Instant::now() < deadline, "la siguiente no se publicó");
		tokio::time::sleep(Duration::from_millis(10)).await;
	}
	handle.shutdown().await;
	// tras el apagado no hay más sondeos
	at(&clock, 90 * DAY);
	tokio::time::sleep(Duration::from_millis(100)).await;
	assert_eq!(kids(&jwks(&app).await, "EdDSA").len(), 2);
}

// FR-033: sin clave maestra no se arranca la tarea y el sondeo manual no hace nada
#[tokio::test(flavor = "multi_thread")]
async fn fr033_in_degraded_mode_there_is_no_task_and_ticks_do_nothing() {
	let (km, clock, app) = started(None).await;
	assert!(
		km.spawn_rotation_scheduler(Duration::from_millis(10))
			.is_none()
	);
	at(&clock, 89 * DAY);
	let report = km.rotation_scheduler().tick().await;
	assert!(report.degraded);
	assert!(report.actions.is_empty());
	assert!(kids(&jwks(&app).await, "EdDSA").is_empty());
}
