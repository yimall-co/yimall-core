//! Publicación HTTP de `key-management` (JWKS y descubrimiento) y puertos
//! internos de firma y descifrado, sobre el router y el composition root
//! reales con almacenamiento en memoria. No necesita base de datos.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64};
use http_body_util::BodyExt;
use identity_provider::app::{
	Adapters, KeyManagement, KeyManagementAdapters, build_app_with, build_app_with_keys,
};
use identity_provider::client_registry::infrastructure::key_management_acl::ClientRegistryDiscoveryContributor;
use identity_provider::key_management::application::ports::{
	DiscoveryContext, DiscoveryContributor, DiscoveryDocument,
};
use identity_provider::key_management::application::{KeyOperationError, SET_TYP, SignRequest};
use identity_provider::key_management::infrastructure::config::{
	ISSUER_VAR, KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::key_management::infrastructure::memory::InMemoryStore;
use identity_provider::key_management::interface::http::build_router;
use serde_json::{Map, Value, json};
use tower::ServiceExt;

const ISSUER: &str = "https://idp.yimall.co";

fn key_config(master: Option<[u8; 32]>) -> KeyManagementConfig {
	KeyManagementConfig::from_lookup(move |name| match name {
		n if n == MASTER_KEY_VAR => master.map(|key| STANDARD.encode(key)),
		n if n == ISSUER_VAR => Some(ISSUER.to_owned()),
		_ => None,
	})
}

async fn started(master: Option<[u8; 32]>) -> KeyManagement {
	KeyManagement::start(KeyManagementAdapters::in_memory(&key_config(master)))
		.await
		.expect("el arranque no falla")
}

struct Response {
	status: StatusCode,
	headers: axum::http::HeaderMap,
	body: Value,
}

async fn get(app: &Router, path: &str) -> Response {
	request(app, "GET", path).await
}

async fn request(app: &Router, method: &str, path: &str) -> Response {
	let request = Request::builder()
		.method(method)
		.uri(path)
		.body(Body::empty())
		.expect("solicitud");
	let response = app.clone().oneshot(request).await.expect("respuesta");
	let (parts, body) = response.into_parts();
	let bytes = body.collect().await.expect("cuerpo").to_bytes();
	Response {
		status: parts.status,
		headers: parts.headers,
		body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
	}
}

fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
	response.headers.get(name).and_then(|v| v.to_str().ok())
}

/// Contribuyente de prueba que puede dejar de entregar.
struct Contributor {
	context: DiscoveryContext,
	fields: Map<String, Value>,
	delivering: AtomicBool,
}

impl Contributor {
	fn new(context: DiscoveryContext, fields: Value) -> Arc<Self> {
		let Value::Object(fields) = fields else {
			panic!("objeto")
		};
		Arc::new(Self {
			context,
			fields,
			delivering: AtomicBool::new(true),
		})
	}
}

#[async_trait]
impl DiscoveryContributor for Contributor {
	fn context(&self) -> DiscoveryContext {
		self.context
	}

	async fn contribute(&self, _: DiscoveryDocument) -> Option<Map<String, Value>> {
		self.delivering
			.load(Ordering::SeqCst)
			.then(|| self.fields.clone())
	}
}

fn authorization() -> Arc<Contributor> {
	Contributor::new(
		DiscoveryContext::Authorization,
		json!({"authorization_endpoint": "https://idp.yimall.co/authorize"}),
	)
}

fn registry() -> Arc<dyn DiscoveryContributor> {
	Arc::new(ClientRegistryDiscoveryContributor::new(
		"https://idp.yimall.co/register",
	))
}

fn router(km: &KeyManagement, contributors: Vec<Arc<dyn DiscoveryContributor>>) -> Router {
	build_router(km.http_state(ISSUER, contributors, 1024))
}

fn assert_common_security_headers(response: &Response, label: &str) {
	assert_eq!(
		header(response, "strict-transport-security"),
		Some("max-age=31536000; includeSubDomains"),
		"{label}"
	);
	assert_eq!(
		header(response, "x-content-type-options"),
		Some("nosniff"),
		"{label}"
	);
	assert_eq!(
		header(response, "referrer-policy"),
		Some("no-referrer"),
		"{label}"
	);
	assert!(
		header(response, "content-security-policy")
			.is_some_and(|csp| csp.contains("frame-ancestors 'none'")),
		"{label}"
	);
}

// FR-026, FR-027: JWKS con los cinco algoritmos y Cache-Control de 1 hora
#[tokio::test(flavor = "multi_thread")]
async fn fr026_fr027_the_jwks_lists_the_five_keys_and_is_cacheable_for_an_hour() {
	let km = started(Some([7; 32])).await;
	let response = get(&router(&km, vec![]), "/jwks.json").await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(header(&response, "cache-control"), Some("max-age=3600"));
	let keys = response.body["keys"].as_array().expect("keys");
	assert_eq!(keys.len(), 5);
	for (alg, kty, use_, crv) in [
		("RS256", "RSA", "sig", None),
		("ES256", "EC", "sig", Some("P-256")),
		("EdDSA", "OKP", "sig", Some("Ed25519")),
		("RSA-OAEP", "RSA", "enc", None),
		("RSA-OAEP-256", "RSA", "enc", None),
	] {
		let jwk = keys.iter().find(|k| k["alg"] == alg).expect(alg);
		assert_eq!(jwk["kty"], kty, "{alg}");
		assert_eq!(jwk["use"], use_, "{alg}");
		assert!(jwk["kid"].is_string(), "{alg}");
		assert_eq!(jwk.get("crv").and_then(Value::as_str), crv, "{alg}");
	}
}

// FR-032, NFR-001: ni el JWKS ni el descubrimiento llevan material privado
#[tokio::test(flavor = "multi_thread")]
async fn fr032_nothing_public_carries_private_parameters() {
	let km = started(Some([7; 32])).await;
	let app = router(&km, vec![registry(), authorization()]);
	for path in ["/jwks.json", "/.well-known/openid-configuration"] {
		let response = get(&app, path).await;
		let text = response.body.to_string();
		for private in [
			"\"d\":", "\"p\":", "\"q\":", "\"dp\":", "\"dq\":", "\"qi\":",
		] {
			assert!(!text.contains(private), "{path} {private}");
		}
	}
}

// FR-043, BR-017: cabeceras de seguridad comunes en toda respuesta, también
// las de error y las de método no permitido
#[tokio::test(flavor = "multi_thread")]
async fn fr043_every_response_carries_the_common_security_headers() {
	let km = started(Some([7; 32])).await;
	let app = router(&km, vec![]);
	for (method, path) in [
		("GET", "/jwks.json"),
		("GET", "/.well-known/openid-configuration"),
		("GET", "/.well-known/ssf-configuration"),
		("POST", "/jwks.json"),
	] {
		let response = request(&app, method, path).await;
		assert_common_security_headers(&response, &format!("{method} {path} {}", response.status));
	}
	// FR-027 no cambia: el JWKS conserva su Cache-Control propio
	let jwks = get(&app, "/jwks.json").await;
	assert_eq!(header(&jwks, "cache-control"), Some("max-age=3600"));
}

// FR-033: sin clave maestra arranca, sirve el JWKS (vacío si no hay claves)
// y rechaza firmar y descifrar
#[tokio::test(flavor = "multi_thread")]
async fn fr033_degraded_mode_serves_the_jwks_and_rejects_sign_and_decrypt() {
	let km = started(None).await;
	let response = get(&router(&km, vec![]), "/jwks.json").await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(response.body, json!({"keys": []}));
	let sign = km
		.signer
		.sign(SignRequest {
			algorithm: "RS256",
			payload: b"{}",
			typ: None,
		})
		.await;
	assert_eq!(sign.unwrap_err(), KeyOperationError::CustodyUnavailable);
	assert_eq!(
		km.decryptor.decrypt("a.b.c.d.e").await.unwrap_err(),
		KeyOperationError::CustodyUnavailable
	);
}

// FR-033: la clave maestra válida pero errónea publica las claves guardadas
// y rechaza firmar
#[tokio::test(flavor = "multi_thread")]
async fn fr033_a_wrong_master_key_publishes_stored_keys_but_never_signs() {
	let store = InMemoryStore::new();
	let with_store = |master| {
		let mut adapters = KeyManagementAdapters::in_memory(&key_config(Some(master)));
		adapters.unit_of_work = Arc::new(store.clone());
		adapters.queries = Arc::new(store.clone());
		adapters.material = Arc::new(store.clone());
		adapters
	};
	let first = KeyManagement::start(with_store([1; 32])).await.unwrap();
	assert!(
		first
			.signer
			.sign(SignRequest {
				algorithm: "ES256",
				payload: b"{}",
				typ: None
			})
			.await
			.is_ok()
	);
	let second = KeyManagement::start(with_store([2; 32])).await.unwrap();
	let response = get(&router(&second, vec![]), "/jwks.json").await;
	assert_eq!(response.body["keys"].as_array().unwrap().len(), 5);
	assert_eq!(
		second
			.signer
			.sign(SignRequest {
				algorithm: "ES256",
				payload: b"{}",
				typ: None
			})
			.await
			.unwrap_err(),
		KeyOperationError::CustodyUnavailable
	);
}

// FR-028, FR-029: el documento con los campos propios y los de los contextos
#[tokio::test(flavor = "multi_thread")]
async fn fr028_fr029_the_discovery_document_composes_own_and_contributed_fields() {
	let km = started(Some([7; 32])).await;
	let app = router(&km, vec![registry(), authorization()]);
	let response = get(&app, "/.well-known/openid-configuration").await;
	assert_eq!(response.status, StatusCode::OK);
	let doc = &response.body;
	assert_eq!(doc["issuer"], ISSUER);
	assert_eq!(doc["jwks_uri"], "https://idp.yimall.co/jwks.json");
	assert_eq!(
		doc["registration_endpoint"],
		"https://idp.yimall.co/register"
	);
	assert_eq!(
		doc["id_token_signing_alg_values_supported"],
		json!(["RS256", "ES256", "EdDSA"])
	);
	assert_eq!(
		doc["request_object_signing_alg_values_supported"],
		json!(["none", "RS256", "ES256", "EdDSA"])
	);
	assert_eq!(
		doc["request_object_encryption_enc_values_supported"],
		json!(["A128CBC-HS256", "A256GCM"])
	);
	// El jwks_uri del documento apunta al JWKS publicado
	assert_eq!(get(&app, "/jwks.json").await.status, StatusCode::OK);
}

// FR-038 / decisión 18: sin los campos de un contexto requerido (hoy solo
// client-registry) que nunca entregó => 503
#[tokio::test(flavor = "multi_thread")]
async fn fr038_a_required_context_that_never_delivered_makes_discovery_a_503() {
	let km = started(Some([7; 32])).await;
	let silent = Contributor::new(
		DiscoveryContext::ClientRegistry,
		json!({"registration_endpoint": "https://idp.yimall.co/register"}),
	);
	silent.delivering.store(false, Ordering::SeqCst);
	let response = get(
		&router(&km, vec![silent]),
		"/.well-known/openid-configuration",
	)
	.await;
	assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(response.body["error"], "temporarily_unavailable");
	assert!(response.body["error_description"].is_string());
	assert_common_security_headers(&response, "503");
}

// FR-038: los últimos campos entregados se siguen publicando
#[tokio::test(flavor = "multi_thread")]
async fn fr038_the_last_known_fields_survive_a_context_that_stops_delivering() {
	let km = started(Some([7; 32])).await;
	let auth = authorization();
	let app = router(&km, vec![registry(), auth.clone()]);
	assert_eq!(
		get(&app, "/.well-known/openid-configuration").await.status,
		StatusCode::OK
	);
	auth.delivering.store(false, Ordering::SeqCst);
	let response = get(&app, "/.well-known/openid-configuration").await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(
		response.body["authorization_endpoint"],
		"https://idp.yimall.co/authorize"
	);
}

// Decisión 18: sin authorization (no implementado) el descubrimiento sale con
// los campos de client-registry, sin 503 permanente
#[tokio::test(flavor = "multi_thread")]
async fn decision18_discovery_is_served_without_the_unimplemented_contexts() {
	let km = started(Some([7; 32])).await;
	let response = get(
		&router(&km, vec![registry()]),
		"/.well-known/openid-configuration",
	)
	.await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(
		response.body["registration_endpoint"],
		"https://idp.yimall.co/register"
	);
	assert!(response.body.get("authorization_endpoint").is_none());
}

// FR-041 / decisiones 18 y 23: sin contributor de audit-and-security el
// documento SSF no existe (404 con el cuerpo de error común, ni `{}` ni 503);
// con él, y luego sin entregar, se publican sus metadatos
#[tokio::test(flavor = "multi_thread")]
async fn fr041_the_ssf_document_publishes_audit_and_security_metadata_when_it_exists() {
	let km = started(Some([7; 32])).await;
	let app = router(&km, vec![]);
	let response = get(&app, "/.well-known/ssf-configuration").await;
	assert_eq!(response.status, StatusCode::NOT_FOUND);
	assert_eq!(response.body["error"], "not_found");
	assert!(response.body["error_description"].is_string());
	// client-registry registrado (no aporta al SSF) tampoco lo hace existir
	let app = router(&km, vec![registry()]);
	assert_eq!(
		get(&app, "/.well-known/ssf-configuration").await.status,
		StatusCode::NOT_FOUND
	);
	let audit = Contributor::new(
		DiscoveryContext::AuditAndSecurity,
		json!({"issuer": ISSUER, "delivery_methods_supported": ["urn:ietf:rfc:8935"]}),
	);
	let app = router(&km, vec![registry(), audit.clone()]);
	let response = get(&app, "/.well-known/ssf-configuration").await;
	assert_eq!(response.status, StatusCode::OK);
	assert_eq!(
		response.body["delivery_methods_supported"],
		json!(["urn:ietf:rfc:8935"])
	);
	audit.delivering.store(false, Ordering::SeqCst);
	assert_eq!(
		get(&app, "/.well-known/ssf-configuration").await.status,
		StatusCode::OK
	);
}

// El router completo: client-registry y key-management juntos; solo
// client-registry aporta y es el único requerido (decisión 18)
#[tokio::test(flavor = "multi_thread")]
async fn the_full_app_serves_both_contexts() {
	let km = started(Some([7; 32])).await;
	let config = common::http::app_config(64 * 1024);
	let app = build_app_with_keys(&config, Adapters::in_memory(&config), &km, ISSUER);
	assert_eq!(get(&app, "/jwks.json").await.status, StatusCode::OK);
	let discovery = get(&app, "/.well-known/openid-configuration").await;
	assert_eq!(discovery.status, StatusCode::OK);
	assert_eq!(
		discovery.body["registration_endpoint"],
		"https://idp.yimall.co/register"
	);
	// client-registry sigue respondiendo en su ruta
	assert_eq!(
		get(&app, "/admin/clients").await.status,
		StatusCode::UNAUTHORIZED
	);
	// FR-043: las rutas de ambos contextos y los 404/405 del router completo
	// llevan las cabeceras de seguridad comunes
	for (method, path) in [
		("GET", "/jwks.json"),
		("GET", "/admin/clients"),
		("POST", "/register/x/y"),
		("GET", "/ruta-que-no-existe"),
		("PATCH", "/register"),
	] {
		let response = request(&app, method, path).await;
		assert_common_security_headers(&response, &format!("{method} {path} {}", response.status));
	}
}

/// Verifica un JWS compacto con la clave publicada en el JWKS.
fn verify_with_jwks(jws: &str, jwks: &Value) -> bool {
	let parts: Vec<&str> = jws.split('.').collect();
	let header: Value = serde_json::from_slice(&B64.decode(parts[0]).unwrap()).unwrap();
	let kid = header["kid"].as_str().unwrap();
	let jwk = jwks["keys"]
		.as_array()
		.unwrap()
		.iter()
		.find(|k| k["kid"] == kid && k["alg"] == header["alg"])
		.expect("kid en el JWKS");
	let input = format!("{}.{}", parts[0], parts[1]);
	let signature = B64.decode(parts[2]).unwrap();
	let b = |name: &str| B64.decode(jwk[name].as_str().unwrap()).unwrap();
	match header["alg"].as_str().unwrap() {
		"RS256" => rsa::PublicKey::new(
			rsa::BoxedUint::from_be_slice_vartime(&b("n")),
			rsa::BoxedUint::from_be_slice_vartime(&b("e")),
		)
		.unwrap()
		.pkcs1v15_verify::<sha2::Sha256>(input.as_bytes(), &signature)
		.is_ok(),
		"ES256" => {
			let mut sec1 = vec![0x04];
			sec1.extend(b("x"));
			sec1.extend(b("y"));
			let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&sec1).unwrap();
			let sig = p256::ecdsa::Signature::from_slice(&signature).unwrap();
			p256::ecdsa::signature::Verifier::verify(&key, input.as_bytes(), &sig).is_ok()
		}
		"EdDSA" => {
			let key = ed25519_dalek::VerifyingKey::from_bytes(&b("x").try_into().unwrap()).unwrap();
			let sig = ed25519_dalek::Signature::from_slice(&signature).unwrap();
			ed25519_dalek::Verifier::verify(&key, input.as_bytes(), &sig).is_ok()
		}
		other => panic!("alg {other}"),
	}
}

// FR-021: lo que firma el puerto se verifica con la clave del JWKS publicado
#[tokio::test(flavor = "multi_thread")]
async fn fr021_signed_tokens_verify_with_the_published_jwks() {
	let km = started(Some([7; 32])).await;
	let jwks = get(&router(&km, vec![]), "/jwks.json").await.body;
	for alg in ["RS256", "ES256", "EdDSA"] {
		let jws = km
			.signer
			.sign(SignRequest {
				algorithm: alg,
				payload: br#"{"sub":"u-1"}"#,
				typ: None,
			})
			.await
			.unwrap();
		assert!(verify_with_jwks(&jws, &jwks), "{alg}");
	}
	// FR-040: SET firmado con RS256 y typ secevent+jwt
	let set = km
		.signer
		.sign(SignRequest {
			algorithm: "RS256",
			payload: br#"{"events":{}}"#,
			typ: Some(SET_TYP),
		})
		.await
		.unwrap();
	let header: Value =
		serde_json::from_slice(&B64.decode(set.split('.').next().unwrap()).unwrap()).unwrap();
	assert_eq!(header["typ"], "secevent+jwt");
	assert!(verify_with_jwks(&set, &jwks));
	// FR-022
	assert_eq!(
		km.signer
			.sign(SignRequest {
				algorithm: "none",
				payload: b"{}",
				typ: None
			})
			.await
			.unwrap_err(),
		KeyOperationError::UnsupportedAlgorithm
	);
}

// FR-023: un cliente cifra con la clave publicada en el JWKS y el puerto
// descifra
#[tokio::test(flavor = "multi_thread")]
async fn fr023_a_request_object_encrypted_with_the_published_key_decrypts() {
	let km = started(Some([7; 32])).await;
	let jwks = get(&router(&km, vec![]), "/jwks.json").await.body;
	let jwk = jwks["keys"]
		.as_array()
		.unwrap()
		.iter()
		.find(|k| k["alg"] == "RSA-OAEP-256")
		.unwrap();
	let b = |name: &str| B64.decode(jwk[name].as_str().unwrap()).unwrap();
	let public = rsa::PublicKey::new(
		rsa::BoxedUint::from_be_slice_vartime(&b("n")),
		rsa::BoxedUint::from_be_slice_vartime(&b("e")),
	)
	.unwrap();
	let cek = [0x5A_u8; 32];
	let protected = B64.encode(
		serde_json::to_vec(&json!({
			"alg": "RSA-OAEP-256", "enc": "A256GCM", "kid": jwk["kid"],
		}))
		.unwrap(),
	);
	let iv = [0x77_u8; 12];
	let plaintext = br#"{"response_type":"code"}"#;
	let mut sealed = Aes256Gcm::new_from_slice(&cek)
		.unwrap()
		.encrypt(
			&Nonce::try_from(&iv[..]).unwrap(),
			Payload {
				msg: plaintext,
				aad: protected.as_bytes(),
			},
		)
		.unwrap();
	let tag = sealed.split_off(sealed.len() - 16);
	let jwe = format!(
		"{protected}.{}.{}.{}.{}",
		B64.encode(public.oaep_encrypt::<sha2::Sha256>(&cek).unwrap()),
		B64.encode(iv),
		B64.encode(sealed),
		B64.encode(tag)
	);
	assert_eq!(km.decryptor.decrypt(&jwe).await.unwrap(), plaintext);
}

// US-011 / FR-030: client-registry toma sus algoritmos del catálogo (ACL):
// registra EdDSA y cifrado, que su política por defecto rechazaba
#[tokio::test(flavor = "multi_thread")]
async fn us011_client_registry_validates_against_the_key_management_catalog() {
	let config = common::http::app_config(64 * 1024);
	let app = build_app_with(&config, Adapters::in_memory(&config));
	let register = |extra: Value| {
		let app = app.clone();
		async move {
			let mut body = json!({
				"redirect_uris": ["https://panel.ejemplo.co/callback"],
				"client_name": "Panel de flota",
			});
			body.as_object_mut()
				.unwrap()
				.extend(extra.as_object().unwrap().clone());
			let mut request = Request::builder()
				.method("POST")
				.uri("/register")
				.header("content-type", "application/json")
				.body(Body::from(body.to_string()))
				.unwrap();
			request.extensions_mut().insert(axum::extract::ConnectInfo(
				"203.0.113.9:5000".parse::<std::net::SocketAddr>().unwrap(),
			));
			app.oneshot(request).await.unwrap().status()
		}
	};
	assert_eq!(
		register(json!({"id_token_signed_response_alg": "EdDSA"})).await,
		StatusCode::CREATED
	);
	assert_eq!(
		register(json!({"request_object_encryption_alg": "RSA-OAEP-256",
			"request_object_encryption_enc": "A256GCM"}))
		.await,
		StatusCode::CREATED
	);
	for bad in [
		json!({"id_token_signed_response_alg": "none"}),
		json!({"id_token_signed_response_alg": "HS256"}),
		json!({"request_object_encryption_alg": "RSA1_5"}),
	] {
		assert_eq!(
			register(bad.clone()).await,
			StatusCode::BAD_REQUEST,
			"{bad}"
		);
	}
}
