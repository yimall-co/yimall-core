//! Pruebas de integración del endpoint de registro (RFC 7591) y del de
//! configuración del cliente (RFC 7592) sobre el router real.

mod common;

use axum::http::StatusCode;
use common::http::HttpFixture;
use common::{IP_A, IP_B, REGISTRATION_ENDPOINT, T0, m2m_body, native_body, web_body};
use serde_json::json;

// FR-002 / FR-003 / FR-004: un registro abierto devuelve 201 con la forma de la RFC 7591
#[tokio::test]
async fn fr002_fr003_an_open_registration_returns_201_with_the_client_information() {
	let fx = HttpFixture::new();
	let response = fx.register(IP_A, None, &web_body()).await;

	assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
	assert_eq!(response.content_type(), Some("application/json"));
	response.assert_not_cacheable();
	let json = response.json();
	let client_id = json["client_id"].as_str().expect("client_id");
	assert!((30..=36).contains(&client_id.len()), "{client_id}");
	assert_eq!(json["client_id_issued_at"], T0);
	assert_eq!(
		json["registration_client_uri"],
		format!("{REGISTRATION_ENDPOINT}/{client_id}")
	);
	assert!(
		json["registration_access_token"]
			.as_str()
			.is_some_and(|token| !token.is_empty())
	);
	assert!(
		json["client_secret"]
			.as_str()
			.is_some_and(|secret| !secret.is_empty())
	);
	assert_eq!(json["client_secret_expires_at"], 0);
	assert_eq!(json["token_endpoint_auth_method"], "client_secret_basic");
	assert_eq!(
		json["redirect_uris"],
		json!(["https://panel.ejemplo.co/callback"])
	);
	assert_eq!(json["client_name"], "Panel de flota");
}

// FR-004: un cliente público no recibe `client_secret`
#[tokio::test]
async fn fr004_a_public_client_gets_no_secret() {
	let fx = HttpFixture::new();
	let response = fx.register(IP_A, None, &native_body()).await;
	assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
	let json = response.json();
	assert!(json.get("client_secret").is_none());
	assert!(json.get("client_secret_expires_at").is_none());
	assert!(json["registration_access_token"].is_string());
}

// FR-007 / FR-008: con un initial access token válido se registra `client_credentials`
#[tokio::test]
async fn fr007_a_registration_with_an_initial_access_token_is_created() {
	let fx = HttpFixture::new();
	let (_, token) = fx.issue_initial_token().await;

	// El esquema `Bearer` no distingue mayúsculas (RFC 9110).
	let response = fx
		.post("/register")
		.header("Authorization", &format!("bearer {token}"))
		.json(&m2m_body())
		.send()
		.await;
	assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
	assert_eq!(
		response.json()["grant_types"],
		json!(["client_credentials"])
	);

	// FR-010: el token es de un solo uso.
	let reused = fx.register(IP_A, Some(&token), &m2m_body()).await;
	assert_eq!(reused.status, StatusCode::UNAUTHORIZED);
}

// FR-021: un registro abierto no puede pedir `client_credentials`
#[tokio::test]
async fn fr021_an_open_registration_cannot_ask_for_client_credentials() {
	let fx = HttpFixture::new();
	let response = fx.register(IP_A, None, &m2m_body()).await;
	assert_eq!(response.status, StatusCode::BAD_REQUEST);
	assert_eq!(response.json()["error"], "invalid_client_metadata");
}

// FR-055 … FR-067: flujo completo POST → GET → PUT → DELETE
#[tokio::test]
async fn fr055_to_fr067_the_full_management_flow() {
	let fx = HttpFixture::new();
	let (client_id, token) = fx.registered(IP_A, &web_body()).await;
	let path = format!("/register/{client_id}");

	// GET: 200 con los metadatos, sin `client_secret` ni token nuevo (FR-055, FR-056).
	let read = fx.get(&path).bearer(&token).send().await;
	assert_eq!(read.status, StatusCode::OK, "{}", read.text());
	read.assert_not_cacheable();
	let json = read.json();
	assert_eq!(json["client_id"], client_id.as_str());
	assert!(json.get("client_secret").is_none());
	assert!(json.get("registration_access_token").is_none());

	// PUT: 200 con metadatos completos y un registration access token nuevo (FR-057, FR-061).
	let mut update = web_body();
	update["client_name"] = json!("Panel de flota v2");
	let put = fx.put(&path).bearer(&token).json(&update).send().await;
	assert_eq!(put.status, StatusCode::OK, "{}", put.text());
	put.assert_not_cacheable();
	let put_json = put.json();
	assert_eq!(put_json["client_name"], "Panel de flota v2");
	let new_token = put_json["registration_access_token"]
		.as_str()
		.expect("token nuevo")
		.to_owned();
	assert_ne!(new_token, token);

	// El token anterior ya no vale (FR-061, FR-067).
	let stale = fx.get(&path).bearer(&token).send().await;
	assert_eq!(stale.status, StatusCode::UNAUTHORIZED);

	// DELETE: 204 sin cuerpo (FR-065).
	let delete = fx.delete(&path).bearer(&new_token).send().await;
	assert_eq!(delete.status, StatusCode::NO_CONTENT);
	assert!(delete.body.is_empty());
	delete.assert_not_cacheable();

	// El cliente queda revocado: su token ya no sirve (FR-066, FR-068).
	let after = fx.get(&path).bearer(&new_token).send().await;
	assert_eq!(after.status, StatusCode::UNAUTHORIZED);
	let again = fx.delete(&path).bearer(&new_token).send().await;
	assert_eq!(again.status, StatusCode::UNAUTHORIZED);
}

// FR-068: un cliente revocado por el administrador recibe 401
#[tokio::test]
async fn fr068_a_revoked_client_gets_401() {
	let fx = HttpFixture::new();
	let (client_id, token) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&client_id, "revoke").await;
	let response = fx
		.get(&format!("/register/{client_id}"))
		.bearer(&token)
		.send()
		.await;
	assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}

// FR-069: un cliente suspendido recibe 403 en la RFC 7592
#[tokio::test]
async fn fr069_a_suspended_client_gets_403() {
	let fx = HttpFixture::new();
	let (client_id, token) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&client_id, "suspend").await;
	let path = format!("/register/{client_id}");
	for response in [
		fx.get(&path).bearer(&token).send().await,
		fx.put(&path).bearer(&token).json(&web_body()).send().await,
		fx.delete(&path).bearer(&token).send().await,
	] {
		assert_eq!(response.status, StatusCode::FORBIDDEN, "{response:?}");
		assert_eq!(response.json()["error"], "access_denied");
	}
	// Reactivado, vuelve a funcionar con el mismo token.
	fx.admin_action(&client_id, "reactivate").await;
	let response = fx.get(&path).bearer(&token).send().await;
	assert_eq!(response.status, StatusCode::OK);
}

// FR-053 / FR-054: el sexto registro de una IP en una hora recibe 429 con Retry-After
#[tokio::test]
async fn fr053_the_sixth_registration_from_one_ip_is_rate_limited() {
	let fx = HttpFixture::new();
	for _ in 0..5 {
		let response = fx.register(IP_A, None, &native_body()).await;
		assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
	}
	let limited = fx.register(IP_A, None, &native_body()).await;
	assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
	let retry_after: u64 = limited
		.header("retry-after")
		.expect("Retry-After")
		.parse()
		.expect("segundos");
	assert!((1..=3600).contains(&retry_after), "{retry_after}");
	assert_eq!(limited.json()["error"], "too_many_requests");
	limited.assert_not_cacheable();

	// Otra IP no se ve afectada.
	let other = fx.register(IP_B, None, &native_body()).await;
	assert_eq!(other.status, StatusCode::CREATED);

	// Pasada la ventana, la IP vuelve a poder registrar.
	fx.clock.advance_secs(retry_after as i64);
	let later = fx.register(IP_A, None, &native_body()).await;
	assert_eq!(later.status, StatusCode::CREATED, "{}", later.text());
}

// D-21: la IP sale del socket; `X-Forwarded-For` y similares se ignoran
#[tokio::test]
async fn d21_the_client_ip_comes_from_the_socket_not_from_forwarding_headers() {
	let fx = HttpFixture::new();
	for _ in 0..5 {
		let response = fx
			.post("/register")
			.ip(IP_A)
			.header("X-Forwarded-For", IP_B)
			.header("Forwarded", &format!("for={IP_B}"))
			.header("X-Real-IP", IP_B)
			.json(&native_body())
			.send()
			.await;
		assert_eq!(response.status, StatusCode::CREATED);
	}
	// Mismo socket con otra IP anunciada: sigue limitado.
	let spoofed = fx
		.post("/register")
		.ip(IP_A)
		.header("X-Forwarded-For", "192.0.2.99")
		.json(&native_body())
		.send()
		.await;
	assert_eq!(spoofed.status, StatusCode::TOO_MANY_REQUESTS);
	// Otro socket que anuncia la IP agotada: no está limitado.
	let other_socket = fx
		.post("/register")
		.ip(IP_B)
		.header("X-Forwarded-For", IP_A)
		.json(&native_body())
		.send()
		.await;
	assert_eq!(other_socket.status, StatusCode::CREATED);
}

// D-21: una IPv4 mapeada en IPv6 cuenta como la misma IPv4
#[tokio::test]
async fn d21_an_ipv4_mapped_ipv6_address_counts_as_the_ipv4() {
	let fx = HttpFixture::new();
	for _ in 0..5 {
		let response = fx
			.register("::ffff:203.0.113.10", None, &native_body())
			.await;
		assert_eq!(response.status, StatusCode::CREATED);
	}
	let limited = fx.register(IP_A, None, &native_body()).await;
	assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
}

// FR-067: un `Authorization` que no es Bearer en el registro es 401, no un registro abierto
#[tokio::test]
async fn fr067_a_non_bearer_authorization_is_not_an_open_registration() {
	let fx = HttpFixture::new();
	for header in ["Basic dXNlcjpwYXNz", "Bearer", "Bearer a b", "token"] {
		let response = fx
			.post("/register")
			.header("Authorization", header)
			.json(&native_body())
			.send()
			.await;
		assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{header}");
		assert_eq!(response.json()["error"], "invalid_token");
	}
	assert_eq!(fx.store_client_count().await, 0);
}
