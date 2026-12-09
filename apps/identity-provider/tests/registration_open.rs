//! US-001 (registro abierto) y US-010 (software statement), a nivel de caso
//! de uso con adaptadores en memoria.

mod common;

use common::*;
use serde_json::{Value, json};

// FR-001, FR-002, FR-007: un registro abierto válido crea un cliente activo
// con todas sus credenciales y metadatos
#[tokio::test]
async fn fr001_fr002_fr007_open_registration_creates_an_active_client() {
	let fx = Fixture::new();
	let body = json!({
		"redirect_uris": ["https://panel.ejemplo.co/callback"],
		"grant_types": ["authorization_code"],
		"response_types": ["code"],
		"token_endpoint_auth_method": "client_secret_basic",
		"client_name": "Panel de flota",
	});

	let json = ok_json(fx.register_open(&body).await);

	let client_id = json["client_id"].as_str().unwrap();
	assert!(json["registration_access_token"].is_string());
	assert_eq!(
		json["registration_client_uri"],
		format!("{REGISTRATION_ENDPOINT}/{client_id}")
	);
	assert_eq!(json["client_id_issued_at"], T0);
	assert_eq!(json["client_name"], "Panel de flota");
	assert_eq!(
		json["redirect_uris"],
		json!(["https://panel.ejemplo.co/callback"])
	);
	assert_eq!(json["grant_types"], json!(["authorization_code"]));
	assert_eq!(json["response_types"], json!(["code"]));
	let stored = fx.client(client_id).await.expect("el cliente se guardó");
	assert_eq!(stored.status().as_str(), "active");
}

// FR-003, NFR-002: con método de secreto se entrega un client_secret que no expira
#[tokio::test]
async fn fr003_secret_methods_deliver_a_non_expiring_client_secret() {
	for method in ["client_secret_basic", "client_secret_post"] {
		let fx = Fixture::new();
		let body = web_body_with(json!({ "token_endpoint_auth_method": method }));
		let json = ok_json(fx.register_open(&body).await);
		assert!(json["client_secret"].is_string(), "{method}");
		assert_eq!(json["client_secret_expires_at"], 0, "{method}");
		let stored = fx
			.client(json["client_id"].as_str().unwrap())
			.await
			.unwrap();
		assert!(stored.has_secret());
	}
}

// FR-004: los métodos sin secreto no reciben client_secret
#[tokio::test]
async fn fr004_methods_without_secret_get_no_client_secret() {
	let fx = Fixture::new();
	let native = ok_json(fx.register_open(&native_body()).await);
	assert!(native.get("client_secret").is_none());
	assert!(native.get("client_secret_expires_at").is_none());

	let backend = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
	}));
	let backend = ok_json(fx.register_open(&backend).await);
	assert!(backend.get("client_secret").is_none());
	let stored = fx
		.client(backend["client_id"].as_str().unwrap())
		.await
		.unwrap();
	assert!(!stored.has_secret());
}

// FR-005, BR-001, FR-006: nivel tercero y origen abierto
#[tokio::test]
async fn fr005_fr006_br001_the_client_is_third_party_with_open_origin() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	let stored = fx
		.client(json["client_id"].as_str().unwrap())
		.await
		.unwrap();
	assert_eq!(stored.trust_level().as_str(), "third_party");
	assert_eq!(stored.origin().as_str(), "open");
}

// FR-012: un cuerpo que no es un objeto JSON válido se rechaza sin crear nada
#[tokio::test]
async fn fr012_a_body_that_is_not_a_json_object_is_rejected() {
	let fx = Fixture::new();
	for body in [
		&b""[..],
		br#"{"redirect_uris": ["#,
		br#"["https://panel.ejemplo.co/callback"]"#,
		b"null",
		b"42",
		br#""texto""#,
		&[0xff, 0xfe, 0x00],
	] {
		assert_invalid_client_metadata(fx.register_raw(IP_A, None, body).await);
	}
	assert_eq!(fx.client_count().await, 0);
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// FR-013: los metadatos desconocidos se ignoran y no se devuelven
#[tokio::test]
async fn fr013_unknown_metadata_is_ignored_and_not_returned() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "color_favorito": "azul" }));
	let json = ok_json(fx.register_open(&body).await);
	assert!(json.get("color_favorito").is_none());
}

// FR-013, BR-020: un metadato con etiqueta de idioma se trata como desconocido
#[tokio::test]
async fn fr013_br020_language_tagged_metadata_is_unrecognized() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"client_name": "Panel de flota",
		"client_name#es": "Panel de flota en español",
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert_eq!(json["client_name"], "Panel de flota");
	assert!(json.get("client_name#es").is_none());
}

// FR-013: los campos de solo respuesta que el cliente envíe se ignoran
#[tokio::test]
async fn fr013_response_only_fields_in_the_request_are_ignored() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"client_id": "elegido-por-el-cliente",
		"client_secret": "elegido-por-el-cliente",
		"registration_access_token": "elegido-por-el-cliente",
		"registration_client_uri": "https://evil.example/register/x",
		"client_id_issued_at": 1,
		"client_secret_expires_at": 99,
	}));
	let json = ok_json(fx.register_open(&body).await);
	assert_ne!(json["client_id"], "elegido-por-el-cliente");
	assert_ne!(json["client_secret"], "elegido-por-el-cliente");
	assert_ne!(json["registration_access_token"], "elegido-por-el-cliente");
	assert!(
		json["registration_client_uri"]
			.as_str()
			.unwrap()
			.starts_with(REGISTRATION_ENDPOINT)
	);
	assert_eq!(json["client_id_issued_at"], T0);
	assert_eq!(json["client_secret_expires_at"], 0);
}

// FR-012: un tipo JSON equivocado en un campo es invalid_client_metadata
#[tokio::test]
async fn fr012_a_wrongly_typed_field_is_invalid_client_metadata() {
	let fx = Fixture::new();
	for wrong in [
		json!({ "grant_types": "authorization_code" }),
		json!({ "grant_types": [1] }),
		json!({ "client_name": 7 }),
		json!({ "contacts": "flota@ejemplo.co" }),
		json!({ "scope": ["openid"] }),
		json!({ "redirect_uris": "https://panel.ejemplo.co/callback" }),
		json!({ "token_endpoint_auth_method": ["none"] }),
		json!({ "jwks": "no-es-un-objeto" }),
	] {
		let body = web_body_with(wrong);
		assert_invalid_client_metadata(fx.register_open(&body).await);
	}
	assert_eq!(fx.client_count().await, 0);
}

// FR-013: un valor null equivale a un metadato ausente
#[tokio::test]
async fn fr013_null_means_absent() {
	let fx = Fixture::new();
	let mut raw = web_body();
	raw["grant_types"] = Value::Null;
	raw["scope"] = Value::Null;
	raw["client_name"] = Value::Null;
	let json = ok_json(fx.register_open(&raw).await);
	assert_eq!(json["grant_types"], json!(["authorization_code"]));
	assert!(json.get("client_name").is_none());
}

// FR-001, BR-010: dos registros con los mismos metadatos crean dos clientes
#[tokio::test]
async fn fr001_br010_two_registrations_with_the_same_metadata_create_two_clients() {
	let fx = Fixture::new();
	let first = ok_json(fx.register_open(&web_body()).await);
	let second = ok_json(fx.register_open(&web_body()).await);
	assert_ne!(first["client_id"], second["client_id"]);
	assert_eq!(fx.client_count().await, 2);
}

// NFR-007: el client_id es alfanumérico de 30 a 36 caracteres y único
#[tokio::test]
async fn nfr007_the_client_id_is_alphanumeric_30_to_36_chars_and_unique() {
	let fx = Fixture::with_real_generator();
	let mut seen = std::collections::HashSet::new();
	for n in 0..4 {
		// Cada IP distinta evita el límite de 5 por hora.
		let json = ok_json(
			fx.register_as(&format!("203.0.113.{}", n + 1), None, &web_body())
				.await,
		);
		let id = json["client_id"].as_str().unwrap().to_owned();
		assert!((30..=36).contains(&id.len()), "{id}");
		assert!(id.bytes().all(|b| b.is_ascii_alphanumeric()), "{id}");
		assert!(seen.insert(id));
	}
}

// BR-010, NFR-007: un client_id ya usado nunca se reutiliza; se genera otro
#[tokio::test]
async fn br010_a_colliding_client_id_is_never_reused() {
	let fx = Fixture::new();
	fx.generator
		.force_client_ids(&[FIXED_CLIENT_ID, FIXED_CLIENT_ID]);
	let first = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(first["client_id"], FIXED_CLIENT_ID);
	let second = ok_json(fx.register_open(&web_body()).await);
	assert_ne!(second["client_id"], FIXED_CLIENT_ID);
	assert_eq!(fx.client_count().await, 2);
}

// BR-010: un cliente revocado se conserva y su client_id no se reutiliza
#[tokio::test]
async fn br010_a_revoked_client_is_kept_and_its_id_is_not_reused() {
	let fx = Fixture::new();
	fx.generator
		.force_client_ids(&[FIXED_CLIENT_ID, FIXED_CLIENT_ID]);
	let first = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(first["client_id"], FIXED_CLIENT_ID);
	fx.revoke(FIXED_CLIENT_ID).await;

	let second = ok_json(fx.register_open(&web_body()).await);
	assert_ne!(second["client_id"], FIXED_CLIENT_ID);
	let kept = fx.client(FIXED_CLIENT_ID).await.expect("se conserva");
	assert_eq!(kept.status().as_str(), "revoked");
}

// FR-001, SPEC sección 13: si falla el almacenamiento no hay cliente, ni
// intento anotado, ni auditoría, ni eventos publicados
#[tokio::test]
async fn fr001_a_storage_failure_creates_no_client_and_publishes_nothing() {
	let fx = Fixture::new();
	fx.store.fail_next_commit();
	assert_unavailable(fx.register_open(&web_body()).await);
	assert_eq!(fx.client_count().await, 0);
	assert!(fx.audit().await.is_empty());
	assert!(fx.publisher.published().is_empty());
	assert_eq!(fx.completed_registrations(IP_A).await, 0);

	// El fallo era de un solo uso: el reintento funciona.
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-014, FR-010: un software_statement se rechaza sin crear el cliente
#[tokio::test]
async fn fr014_an_open_registration_with_a_software_statement_is_rejected() {
	let fx = Fixture::new();
	let body = web_body_with(json!({ "software_statement": "eyJhbGciOiJSUzI1NiJ9.e30.firma" }));
	assert_invalid_software_statement(fx.register_open(&body).await);
	assert_eq!(fx.client_count().await, 0);
	assert_eq!(fx.completed_registrations(IP_A).await, 0);
}

// FR-014: la misma solicitud sin software_statement se registra
#[tokio::test]
async fn fr014_the_same_request_without_a_software_statement_is_registered() {
	let fx = Fixture::new();
	assert!(fx.register_open(&web_body()).await.is_ok());
}

// FR-014: un software_statement null equivale a ausente
#[tokio::test]
async fn fr014_a_null_software_statement_is_absent() {
	let fx = Fixture::new();
	let mut body = web_body();
	body["software_statement"] = Value::Null;
	assert!(fx.register_open(&body).await.is_ok());
}

// FR-014, FR-012: el software_statement gana a un tipo equivocado, y el
// cuerpo inválido sigue siendo invalid_client_metadata
#[tokio::test]
async fn fr014_a_software_statement_is_reported_before_field_type_errors() {
	let fx = Fixture::new();
	let body = web_body_with(json!({
		"software_statement": "x.y.z",
		"grant_types": "mal",
	}));
	assert_invalid_software_statement(fx.register_open(&body).await);
}
