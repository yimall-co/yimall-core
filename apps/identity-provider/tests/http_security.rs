//! Límites de tamaño, secretos y TLS-agnóstico del borde HTTP.

mod common;

use axum::http::StatusCode;
use common::http::HttpFixture;
use common::{IP_A, native_body, web_body, web_body_with};
use serde_json::json;

// D-16: un cuerpo mayor que el límite se rechaza y no crea nada
#[tokio::test]
async fn d16_a_body_over_the_limit_is_rejected() {
	let fx = HttpFixture::new();
	let padding = "x".repeat(70 * 1024);
	let body = web_body_with(json!({"client_name": padding}));
	let response = fx.register(IP_A, None, &body).await;
	assert_eq!(response.status, StatusCode::PAYLOAD_TOO_LARGE);
	assert_eq!(response.json()["error"], "invalid_client_metadata");
	response.assert_not_cacheable();
	assert_eq!(fx.store_client_count().await, 0);
}

// D-16: el límite es configurable y también aplica al PUT
#[tokio::test]
async fn d16_the_limit_is_configurable_and_applies_to_updates() {
	let fx = HttpFixture::with_max_body(512);
	let (client_id, token) = fx.registered(IP_A, &native_body()).await;
	let big = json!({"client_name": "y".repeat(2048)});
	let put = fx
		.put(&format!("/register/{client_id}"))
		.bearer(&token)
		.json(&big)
		.send()
		.await;
	assert_eq!(put.status, StatusCode::PAYLOAD_TOO_LARGE);
	// Un cuerpo dentro del límite sigue pasando.
	let ok = fx.register(common::IP_B, None, &native_body()).await;
	assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.text());
}

// NFR-002: las lecturas nunca devuelven secretos ni tokens de registro
#[tokio::test]
async fn nfr002_reads_never_return_secrets_or_registration_tokens() {
	let fx = HttpFixture::new();
	let created = fx.register(IP_A, None, &web_body()).await.json();
	let secret = created["client_secret"]
		.as_str()
		.expect("secreto")
		.to_owned();
	let token = created["registration_access_token"]
		.as_str()
		.expect("token")
		.to_owned();
	let client_id = created["client_id"].as_str().expect("id").to_owned();

	let reads = [
		fx.get(&format!("/register/{client_id}"))
			.bearer(&token)
			.send()
			.await,
		fx.get("/admin/clients").admin().send().await,
		fx.get(&format!("/admin/clients/{client_id}"))
			.admin()
			.send()
			.await,
		fx.get("/admin/audit-events").admin().send().await,
	];
	for read in reads {
		assert_eq!(read.status, StatusCode::OK);
		let text = read.text();
		assert!(!text.contains(&secret), "{text}");
		// Ojo: el valor `client_secret_basic` del método no cuenta como miembro.
		assert!(!text.contains(r#""client_secret""#), "{text}");
		for forbidden in ["secret_hash", "token_hash"] {
			assert!(!text.contains(forbidden), "{text}");
		}
	}
	let others = [
		fx.get("/admin/clients").admin().send().await.text(),
		fx.get("/admin/audit-events").admin().send().await.text(),
	];
	for text in others {
		assert!(!text.contains(&token), "{text}");
	}
}

// NFR-003: los eventos publicados y la auditoría no contienen valores en claro
#[tokio::test]
async fn nfr003_audit_and_events_hold_no_plaintext_credentials() {
	let fx = HttpFixture::new();
	let (_, initial) = fx.issue_initial_token().await;
	let created = fx.register(IP_A, Some(&initial), &web_body()).await.json();
	let secret = created["client_secret"]
		.as_str()
		.expect("secreto")
		.to_owned();
	let token = created["registration_access_token"]
		.as_str()
		.expect("token")
		.to_owned();
	let audit = fx.get("/admin/audit-events").admin().send().await.text();
	let published = format!("{:?}", fx.publisher.published());
	for value in [&secret, &token, &initial] {
		assert!(!audit.contains(value.as_str()), "{audit}");
		assert!(!published.contains(value.as_str()), "{published}");
	}
}

// FR-043 de key-management / FR-030..033 y BR-010 de audit-and-security:
// toda respuesta del router de client-registry (éxito, 4xx, 404, 405, 413)
// lleva las cabeceras de seguridad comunes y conserva no-store / Pragma
#[tokio::test]
async fn fr043_every_client_registry_response_carries_the_common_security_headers() {
	let fx = HttpFixture::with_max_body(512);
	let (client_id, token) = fx.registered(IP_A, &native_body()).await;
	let oversized = json!({"client_name": "z".repeat(2048)});
	let responses = [
		(
			"201 registro",
			fx.register(common::IP_B, None, &native_body()).await,
		),
		(
			"200 lectura",
			fx.get(&format!("/register/{client_id}"))
				.bearer(&token)
				.send()
				.await,
		),
		(
			"400 cuerpo inválido",
			fx.post("/register").raw_body("no es json").send().await,
		),
		("401 sin token", fx.get("/admin/clients").send().await),
		(
			"404 ruta desconocida",
			fx.get("/ruta-que-no-existe").send().await,
		),
		(
			"405 método no permitido",
			fx.request("PATCH", "/register").send().await,
		),
		(
			"413 cuerpo excesivo",
			fx.post("/register").json(&oversized).send().await,
		),
	];
	for (label, response) in &responses {
		assert_eq!(
			response.header("strict-transport-security"),
			Some("max-age=31536000; includeSubDomains"),
			"{label}"
		);
		assert_eq!(
			response.header("x-content-type-options"),
			Some("nosniff"),
			"{label}"
		);
		assert_eq!(
			response.header("referrer-policy"),
			Some("no-referrer"),
			"{label}"
		);
		assert_eq!(
			response.header("content-security-policy"),
			Some("frame-ancestors 'none'"),
			"{label}"
		);
		// RFC 7591/7592 se conserva
		response.assert_not_cacheable();
	}
	let statuses: Vec<u16> = responses.iter().map(|(_, r)| r.status.as_u16()).collect();
	assert_eq!(statuses, [201, 200, 400, 401, 404, 405, 413]);
}
