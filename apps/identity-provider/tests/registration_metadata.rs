//! US-002 a US-007: validación de metadatos en el registro, a nivel de caso
//! de uso (códigos de error y valores por defecto), y FR-092 con un
//! `JwksFetcher` falso.

mod common;

use common::*;
use identity_provider::client_registry::application::RegistryConfig;
use identity_provider::client_registry::domain::{AlgorithmPolicy, Scope, ScopeCatalog, ScopeSet};
use serde_json::json;

fn scope_set_of(raw: &str) -> ScopeSet {
	ScopeSet::new(raw.split(' ').map(|s| Scope::parse(s).unwrap()))
}

// ---- US-002: grant types y response types -------------------------------

// FR-015: sin grant_types se asigna authorization_code
#[tokio::test]
async fn fr015_missing_grant_types_default_to_authorization_code() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(json["grant_types"], json!(["authorization_code"]));
}

// FR-016: sin response_types se asigna code
#[tokio::test]
async fn fr016_missing_response_types_default_to_code() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "grant_types": ["authorization_code"] }));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(json["response_types"], json!(["code"]));
}

// FR-017, BR-012: una combinación admitida de grant types se registra
#[tokio::test]
async fn fr017_a_supported_grant_type_combination_is_registered() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"grant_types": ["authorization_code", "refresh_token"],
		"response_types": ["code"],
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(
		json["grant_types"],
		json!(["authorization_code", "refresh_token"])
	);
}

// FR-017, BR-012: un grant type no admitido se rechaza
#[tokio::test]
async fn fr017_br012_an_unsupported_grant_type_is_rejected() {
	let fx = Fixture::new();
	for grant_types in [
		json!(["authorization_code", "implicit"]),
		json!(["password"]),
		json!(["urn:ietf:params:oauth:grant-type:device_code"]),
	] {
		let body = web_body_with(json!({ "grant_types": grant_types }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	assert_eq!(fx.client_count().await, 0);
}

// FR-018, BR-012: un response type distinto de code se rechaza
#[tokio::test]
async fn fr018_br012_a_response_type_other_than_code_is_rejected() {
	let fx = Fixture::new();
	for response_types in [
		json!(["token"]),
		json!(["id_token"]),
		json!(["code", "id_token"]),
	] {
		let body = web_body_with(json!({ "response_types": response_types }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
}

// FR-019: authorization_code sin el response type code se rechaza
#[tokio::test]
async fn fr019_authorization_code_without_the_code_response_type_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"grant_types": ["authorization_code"],
		"response_types": [],
	}));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// FR-020, FR-016: el response type code sin authorization_code se rechaza
#[tokio::test]
async fn fr020_fr016_the_code_response_type_without_authorization_code_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "grant_types": ["refresh_token"] }));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// FR-021, BR-002: un registro abierto no puede pedir client_credentials
#[tokio::test]
async fn fr021_br002_an_open_registration_cannot_ask_for_client_credentials() {
	let fx = Fixture::new();
	for grant_types in [
		json!(["client_credentials"]),
		json!(["authorization_code", "client_credentials"]),
	] {
		let body = web_body_with(json!({
			"grant_types": grant_types,
			"token_endpoint_auth_method": "client_secret_basic",
		}));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	assert_eq!(fx.client_count().await, 0);
}

// FR-016, FR-020: un cliente máquina a máquina sin response_types falla
// por incoherencia; con response_types vacío se registra
#[tokio::test]
async fn fr016_fr020_machine_to_machine_needs_empty_response_types() {
	let fx = Fixture::new();
	fx.issue_token("iat-a").await;
	fx.issue_token("iat-b").await;
	let mut missing = m2m_body();
	missing.as_object_mut().unwrap().remove("response_types");
	assert_invalid_client_metadata(fx.register_with_token("iat-a", &missing).await);

	let json = ok_json(fx.register_with_token("iat-b", &m2m_body()).await);
	assert_eq!(json["response_types"], json!([]));
	assert_eq!(json["grant_types"], json!(["client_credentials"]));
	// Sin redirect_uris no se devuelve el campo.
	assert!(json.get("redirect_uris").is_none());
}

// FR-022, BR-003: client_credentials con el método none se rechaza incluso
// con initial access token
#[tokio::test]
async fn fr022_br003_client_credentials_with_method_none_is_rejected_even_with_a_token() {
	let fx = Fixture::new();
	fx.issue_token("iat-7Q2x").await;
	let body = merge(m2m_body(), json!({ "token_endpoint_auth_method": "none" }));
	assert_invalid_client_metadata(fx.register_with_token("iat-7Q2x", &body).await);
	assert_eq!(fx.client_count().await, 0);
}

// ---- US-003: redirect URIs --------------------------------------------------

// FR-029: authorization_code sin redirect URIs
#[tokio::test]
async fn fr029_authorization_code_without_redirect_uris_is_rejected() {
	let fx = Fixture::new();
	let missing = json!({ "grant_types": ["authorization_code"] });
	assert_invalid_redirect_uri(fx.register_open(&missing).await);
	let empty = json!({ "grant_types": ["authorization_code"], "redirect_uris": [] });
	assert_invalid_redirect_uri(fx.register_open(&empty).await);
	assert_eq!(fx.client_count().await, 0);
}

fn redirect_body(uris: &[&str]) -> serde_json::Value {
	web_body_with(json!({ "redirect_uris": uris }))
}

// FR-030, BR-016: una redirect URI que no es absoluta se rechaza
#[tokio::test]
async fn fr030_a_non_absolute_redirect_uri_is_rejected() {
	let fx = Fixture::new();
	for uri in ["/callback", "panel.ejemplo.co/callback"] {
		assert_invalid_redirect_uri(fx.register_open(&redirect_body(&[uri])).await);
	}
}

// FR-031: una redirect URI con fragmento se rechaza
#[tokio::test]
async fn fr031_a_redirect_uri_with_a_fragment_is_rejected() {
	let fx = Fixture::new();
	let body = redirect_body(&["https://panel.ejemplo.co/callback#inicio"]);
	assert_invalid_redirect_uri(fx.register_open(&body).await);
}

// FR-032, BR-016: una redirect URI con comodín se rechaza
#[tokio::test]
async fn fr032_a_wildcard_redirect_uri_is_rejected() {
	let fx = Fixture::new();
	for uri in [
		"https://*.ejemplo.co/callback",
		"https://panel.ejemplo.co/*",
	] {
		assert_invalid_redirect_uri(fx.register_open(&redirect_body(&[uri])).await);
	}
}

// FR-033, BR-016: un cliente web registra https o http://localhost
#[tokio::test]
async fn fr033_a_web_client_may_register_https_or_localhost() {
	let fx = Fixture::new();
	for uri in [
		"https://panel.ejemplo.co/callback",
		"http://localhost/callback",
		"http://localhost:3000/callback",
	] {
		let json = ok_json(fx.register_open(&redirect_body(&[uri])).await);
		assert_eq!(json["redirect_uris"], json!([uri]));
	}
}

// FR-033, BR-016: un cliente web no puede registrar otras redirect URIs
#[tokio::test]
async fn fr033_a_web_client_cannot_register_other_redirect_uris() {
	let fx = Fixture::new();
	for uri in [
		"http://panel.ejemplo.co/callback",
		"http://127.0.0.1:3000/callback",
		"co.yimall.app:/callback",
	] {
		assert_invalid_redirect_uri(fx.register_open(&redirect_body(&[uri])).await);
	}
}

// FR-034, BR-016: un cliente nativo registra https, loopback o esquema privado
#[tokio::test]
async fn fr034_a_native_client_may_register_https_loopback_or_private_scheme() {
	let fx = Fixture::new();
	for uri in [
		"https://app.ejemplo.co/cb",
		"http://127.0.0.1:51004/cb",
		"http://[::1]:51004/cb",
		"co.yimall.app:/callback",
	] {
		let body = merge(native_body(), json!({ "redirect_uris": [uri] }));
		ok_json(fx.register_as(IP_B, None, &body).await);
	}
}

// FR-034, BR-016: un cliente nativo no puede registrar otras redirect URIs
#[tokio::test]
async fn fr034_a_native_client_cannot_register_other_redirect_uris() {
	let fx = Fixture::new();
	for uri in ["http://app.ejemplo.co/cb", "http://localhost:51004/cb"] {
		let body = merge(native_body(), json!({ "redirect_uris": [uri] }));
		assert_invalid_redirect_uri(fx.register_open(&body).await);
	}
}

// FR-033: una sola redirect URI inválida rechaza toda la solicitud
#[tokio::test]
async fn fr033_one_invalid_redirect_uri_rejects_the_whole_request() {
	let fx = Fixture::new();
	let body = redirect_body(&[
		"https://panel.ejemplo.co/callback",
		"http://panel.ejemplo.co/otro",
	]);
	assert_invalid_redirect_uri(fx.register_open(&body).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-035: sin application_type se asigna web y se aplican sus reglas
#[tokio::test]
async fn fr035_missing_application_type_defaults_to_web_with_its_rules() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(json["application_type"], "web");
	let loopback = json!({ "redirect_uris": ["http://127.0.0.1:51004/cb"] });
	assert_invalid_redirect_uri(fx.register_open(&loopback).await);
}

// FR-036: un application_type desconocido se rechaza
#[tokio::test]
async fn fr036_an_unknown_application_type_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "application_type": "desktop" }));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// ---- US-004: método de autenticación y claves ---------------------------------

// FR-023: sin token_endpoint_auth_method se asigna client_secret_basic
#[tokio::test]
async fn fr023_missing_auth_method_defaults_to_client_secret_basic() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(json["token_endpoint_auth_method"], "client_secret_basic");
	assert!(json["client_secret"].is_string());
}

// FR-024, BR-015: un método no admitido se rechaza
#[tokio::test]
async fn fr024_br015_an_unsupported_auth_method_is_rejected() {
	let fx = Fixture::new();
	for method in ["client_secret_jwt", "tls_client_auth", "secreto"] {
		let body = web_body_with(json!({ "token_endpoint_auth_method": method }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
}

// FR-025: private_key_jwt sin claves públicas se rechaza
#[tokio::test]
async fn fr025_private_key_jwt_without_keys_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "token_endpoint_auth_method": "private_key_jwt" }));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// FR-025: private_key_jwt con claves por valor o por referencia se registra
#[tokio::test]
async fn fr025_private_key_jwt_with_inline_or_remote_keys_is_registered() {
	let fx = Fixture::new();
	let by_uri = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	let json = ok_json(fx.register_open(&by_uri).await);
	assert!(json.get("client_secret").is_none());
	assert_eq!(json["jwks_uri"], "https://panel.ejemplo.co/jwks.json");

	let by_value = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks": rsa_jwks().as_value(),
	}));
	let json = ok_json(fx.register_open(&by_value).await);
	assert!(json.get("client_secret").is_none());
	assert_eq!(json["jwks"], *rsa_jwks().as_value());
}

// FR-026: jwks y jwks_uri a la vez se rechazan
#[tokio::test]
async fn fr026_jwks_and_jwks_uri_together_are_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks": rsa_jwks().as_value(),
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	assert_invalid_client_metadata(fx.register_open(&body).await);
	assert_eq!(fx.jwks.fetch_count(), 0, "no se consulta una URI inválida");
}

// FR-092: un jwks_uri inaccesible o sin JWK Set válido se rechaza al registrar
#[tokio::test]
async fn fr092_an_unreachable_or_invalid_jwks_uri_is_rejected_on_registration() {
	let fx = Fixture::new();
	let uri = "https://panel.ejemplo.co/jwks.json";
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": uri,
	}));
	fx.jwks.set_unreachable(uri);
	assert_invalid_client_metadata(fx.register_open(&body).await);
	fx.jwks.set_invalid_document(uri);
	assert_invalid_client_metadata(fx.register_open(&body).await);
	assert_eq!(fx.client_count().await, 0);
	assert_eq!(fx.jwks.fetch_count(), 2);
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// FR-092: con un jwks_uri accesible se consulta y se registra
#[tokio::test]
async fn fr092_a_reachable_jwks_uri_is_fetched_once_and_registered() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	ok_json(fx.register_open(&body).await);
	assert_eq!(
		fx.jwks.calls(),
		vec!["https://panel.ejemplo.co/jwks.json".to_owned()]
	);
}

// FR-027, BR-014: sin token_endpoint_auth_signing_alg se aceptan RS256 y ES256
#[tokio::test]
async fn fr027_missing_signing_alg_accepts_rs256_and_es256() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert!(json.get("token_endpoint_auth_signing_alg").is_none());
}

// FR-028, BR-014: token_endpoint_auth_signing_alg admite solo RS256 y ES256
#[tokio::test]
async fn fr028_br014_the_auth_signing_alg_admits_only_rs256_and_es256() {
	let fx = Fixture::new();
	let build = |alg: &str| {
		web_body_with(json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
			"token_endpoint_auth_signing_alg": alg,
		}))
	};
	for alg in ["RS256", "ES256"] {
		let json = ok_json(fx.register_as(IP_B, None, &build(alg)).await);
		assert_eq!(json["token_endpoint_auth_signing_alg"], alg);
	}
	for alg in ["HS256", "PS256", "none"] {
		assert_invalid_client_metadata(fx.register_open(&build(alg)).await);
	}
}

// ---- US-005: scopes -----------------------------------------------------------

// FR-037, FR-038, BR-021: los scopes base pedidos se registran sin cambios
#[tokio::test]
async fn fr037_fr038_base_scopes_are_registered_unchanged() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "scope": "openid profile email" }));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(scope_set(&json), vec!["email", "openid", "profile"]);
}

// FR-037, FR-038, BR-006: un scope fuera del catálogo se recorta sin rechazar
#[tokio::test]
async fn fr037_fr038_br006_a_scope_outside_the_catalog_is_trimmed_not_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "scope": "openid profile scope-inexistente" }));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(scope_set(&json), vec!["openid", "profile"]);
	let stored = fx
		.client(json["client_id"].as_str().unwrap())
		.await
		.unwrap();
	assert_eq!(stored.metadata().scope().len(), 2);
}

// FR-037, FR-038, BR-021: un scope del catálogo que no es base se recorta
// para un tercero
#[tokio::test]
async fn fr037_br021_a_non_base_catalog_scope_is_trimmed_for_a_third_party() {
	let catalog = ScopeCatalog::new(
		scope_set_of("openid profile email X"),
		scope_set_of("openid profile email"),
	)
	.unwrap();
	let fx = Fixture::with_config(
		RegistryConfig::new(REGISTRATION_ENDPOINT).with_scope_catalog(catalog),
	);
	let body = web_body_with(json!({ "scope": "openid X" }));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(scope_set(&json), vec!["openid"]);
}

// BR-017: el recorte usa el catálogo de la configuración desplegada
#[tokio::test]
async fn br017_trimming_uses_the_deployed_catalog() {
	let catalog = ScopeCatalog::new(scope_set_of("openid"), scope_set_of("openid")).unwrap();
	let fx = Fixture::with_config(
		RegistryConfig::new(REGISTRATION_ENDPOINT).with_scope_catalog(catalog),
	);
	let body = web_body_with(json!({ "scope": "openid profile" }));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(scope_set(&json), vec!["openid"]);
}

// FR-039, FR-037: sin scopes pedidos se asignan openid, email y profile
#[tokio::test]
async fn fr039_missing_scope_defaults_to_the_base_scopes() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(scope_set(&json), vec!["email", "openid", "profile"]);
}

// FR-039, D-24: un scope vacío se trata como ausente
#[tokio::test]
async fn fr039_d24_an_empty_scope_string_is_treated_as_absent() {
	let fx = Fixture::new();
	let json = ok_json(
		fx.register_open(&web_body_with(json!({ "scope": "" })))
			.await,
	);
	assert_eq!(scope_set(&json), vec!["email", "openid", "profile"]);
	let json = ok_json(
		fx.register_open(&web_body_with(json!({ "scope": "   " })))
			.await,
	);
	assert_eq!(scope_set(&json), vec!["email", "openid", "profile"]);
}

// FR-038, D-7: si se recortan todos los scopes pedidos, la respuesta omite `scope`
#[tokio::test]
async fn fr038_d7_when_every_requested_scope_is_trimmed_the_response_omits_scope() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "scope": "scope-inexistente" }));
	let json = ok_json(fx.register_open(&body).await);
	assert!(json.get("scope").is_none(), "{json}");
}

// ---- US-006: firma, subject_type y URLs -----------------------------------------

// FR-041: sin id_token_signed_response_alg se asigna RS256
#[tokio::test]
async fn fr041_missing_id_token_alg_defaults_to_rs256() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(json["id_token_signed_response_alg"], "RS256");
}

// FR-042, BR-014: id_token_signed_response_alg admite solo RS256 y ES256
#[tokio::test]
async fn fr042_br014_the_id_token_alg_admits_only_rs256_and_es256() {
	let fx = Fixture::new();
	for alg in ["RS256", "ES256"] {
		let body = web_body_with(json!({ "id_token_signed_response_alg": alg }));
		let json = ok_json(fx.register_as(IP_B, None, &body).await);
		assert_eq!(json["id_token_signed_response_alg"], alg);
	}
	for alg in ["HS256", "PS256", "none"] {
		let body = web_body_with(json!({ "id_token_signed_response_alg": alg }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
}

// FR-043, BR-013: sin subject_type se asigna public
#[tokio::test]
async fn fr043_missing_subject_type_defaults_to_public() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(json["subject_type"], "public");
}

// FR-044, BR-013: pairwise se rechaza
#[tokio::test]
async fn fr044_br013_pairwise_subject_type_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "subject_type": "pairwise" }));
	assert_invalid_client_metadata(fx.register_open(&body).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-052: las URLs informativas absolutas se aceptan
#[tokio::test]
async fn fr052_absolute_informational_urls_are_accepted() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"logo_uri": "https://panel.ejemplo.co/logo.png",
		"client_uri": "https://panel.ejemplo.co",
		"policy_uri": "https://panel.ejemplo.co/privacidad",
		"tos_uri": "https://panel.ejemplo.co/terminos",
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(json["logo_uri"], "https://panel.ejemplo.co/logo.png");
	assert_eq!(json["policy_uri"], "https://panel.ejemplo.co/privacidad");
}

// FR-052: una URL que no es absoluta se rechaza
#[tokio::test]
async fn fr052_a_non_absolute_url_is_rejected() {
	let fx = Fixture::new();
	for (field, value) in [
		("logo_uri", "/logo.png"),
		("client_uri", "panel.ejemplo.co"),
		("policy_uri", "privacidad.html"),
		("tos_uri", "terminos"),
		("jwks_uri", "/jwks.json"),
		("sector_identifier_uri", "sector.json"),
	] {
		let body = web_body_with(json!({ field: value }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	assert_eq!(fx.jwks.fetch_count(), 0);
}

// ---- US-007 (partes sin bloqueo): cifrado y request objects ------------------------

// FR-046: un metadato enc sin su alg se rechaza
#[tokio::test]
async fn fr046_an_enc_without_its_alg_is_rejected() {
	let fx = Fixture::new();
	for enc in [
		"id_token_encrypted_response_enc",
		"userinfo_encrypted_response_enc",
		"request_object_encryption_enc",
	] {
		let body = web_body_with(json!({ enc: "A128CBC-HS256" }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
}

fn encryption_config() -> RegistryConfig {
	RegistryConfig::new(REGISTRATION_ENDPOINT).with_algorithm_policy(
		AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A128CBC-HS256"]),
	)
}

// FR-048: pedir cifrado del ID token o de userinfo sin claves del cliente
// se rechaza (con una política de cifrado configurada, D-3)
#[tokio::test]
async fn fr048_encrypted_responses_need_client_keys() {
	let fx = Fixture::with_config(encryption_config());
	for alg in [
		"id_token_encrypted_response_alg",
		"userinfo_encrypted_response_alg",
	] {
		let body = web_body_with(json!({ alg: "RSA-OAEP" }));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	let with_keys = web_body_with(json!({
		"id_token_encrypted_response_alg": "RSA-OAEP",
		"jwks": rsa_jwks().as_value(),
	}));
	let json = ok_json(fx.register_open(&with_keys).await);
	// FR-047: sin enc se asigna el valor por defecto de la política.
	assert_eq!(json["id_token_encrypted_response_enc"], "A128CBC-HS256");
}

// FR-048: cifrar request objects no exige claves del cliente
#[tokio::test]
async fn fr048_encrypted_request_objects_do_not_need_client_keys() {
	let fx = Fixture::with_config(encryption_config());
	let body = web_body_with(json!({
		"request_object_encryption_alg": "RSA-OAEP",
		"request_object_encryption_enc": "A128CBC-HS256",
	}));
	ok_json(fx.register_open(&body).await);
}

// FR-045, D-3: con la política del MVP (sin algoritmos de cifrado) se rechaza
#[tokio::test]
async fn fr045_d3_encryption_is_rejected_with_the_default_policy() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"request_object_encryption_alg": "RSA-OAEP",
		"jwks": rsa_jwks().as_value(),
	}));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// FR-049: el algoritmo de firma none se admite para userinfo y request objects
#[tokio::test]
async fn fr049_none_is_accepted_for_userinfo_and_request_objects() {
	let fx = Fixture::new();
	for field in ["userinfo_signed_response_alg", "request_object_signing_alg"] {
		let body = web_body_with(json!({ field: "none" }));
		let json = ok_json(fx.register_as(IP_B, None, &body).await);
		assert_eq!(json[field], "none");
	}
	let body = web_body_with(json!({ "userinfo_signed_response_alg": "HS256" }));
	assert_invalid_client_metadata(fx.register_open(&body).await);
}

// FR-050: request_uris debe ser URL absoluta y https sin firma verificable
#[tokio::test]
async fn fr050_request_uris_must_be_absolute_and_https_without_a_verifiable_signature() {
	let fx = Fixture::new();
	for uri in ["/solicitudes/req-1.jwt", "panel.ejemplo.co/req-1.jwt"] {
		let body = web_body_with(json!({
			"request_object_signing_alg": "none",
			"request_uris": [uri],
		}));
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	let http = "http://panel.ejemplo.co/solicitudes/req-1.jwt";
	for signing in [Some("none"), None] {
		let mut body = web_body_with(json!({ "request_uris": [http] }));
		if let Some(alg) = signing {
			body["request_object_signing_alg"] = json!(alg);
		}
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	let https = "https://panel.ejemplo.co/solicitudes/req-1.jwt";
	let json = ok_json(
		fx.register_open(&web_body_with(json!({ "request_uris": [https] })))
			.await,
	);
	assert_eq!(json["request_uris"], json!([https]));
}

// FR-051: post_logout_redirect_uris
#[tokio::test]
async fn fr051_post_logout_redirect_uris_rules() {
	let fx = Fixture::new();
	let relative = web_body_with(json!({ "post_logout_redirect_uris": ["/sesion-cerrada"] }));
	assert_invalid_client_metadata(fx.register_open(&relative).await);

	let public_http = merge(
		native_body(),
		json!({ "post_logout_redirect_uris": ["http://app.ejemplo.co/sesion-cerrada"] }),
	);
	assert_invalid_client_metadata(fx.register_open(&public_http).await);

	for value in [
		"https://app.ejemplo.co/sesion-cerrada",
		"co.yimall.app:/sesion-cerrada",
	] {
		let body = merge(
			native_body(),
			json!({ "post_logout_redirect_uris": [value] }),
		);
		let json = ok_json(fx.register_as(IP_B, None, &body).await);
		assert_eq!(json["post_logout_redirect_uris"], json!([value]));
	}
}

// FR-093: un cliente confidencial puede registrar http; el registro lo
// conserva
#[tokio::test]
async fn fr093_http_post_logout_for_a_confidential_client_is_accepted() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"post_logout_redirect_uris": ["http://panel.ejemplo.co/sesion-cerrada"],
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(
		json["post_logout_redirect_uris"],
		json!(["http://panel.ejemplo.co/sesion-cerrada"])
	);
}
