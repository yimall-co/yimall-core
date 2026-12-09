//! Mapeo único de errores de dominio a HTTP (D-11, RFC 7591/7592, RFC 6750).

mod common;

use axum::http::StatusCode;
use common::http::HttpFixture;
use common::{IP_A, USER_AUTH, native_body, web_body, web_body_with};
use serde_json::json;

const WWW_AUTHENTICATE_INVALID_TOKEN: &str = r#"Bearer error="invalid_token""#;

// FR-012: cuerpo vacío o JSON inválido → 400 invalid_client_metadata
#[tokio::test]
async fn fr012_an_empty_or_malformed_body_is_invalid_client_metadata() {
	let fx = HttpFixture::new();
	for body in ["", "no es json", "[1,2]"] {
		let response = fx.post("/register").raw_body(body).send().await;
		assert_eq!(response.status, StatusCode::BAD_REQUEST, "{body:?}");
		let json = response.json();
		assert_eq!(json["error"], "invalid_client_metadata");
		assert!(json["error_description"].is_string());
		response.assert_not_cacheable();
	}
}

// FR-031: un redirect URI inválido → 400 invalid_redirect_uri
#[tokio::test]
async fn fr031_a_bad_redirect_uri_is_invalid_redirect_uri() {
	let fx = HttpFixture::new();
	let body = web_body_with(json!({"redirect_uris": ["https://panel.ejemplo.co/cb#frag"]}));
	let response = fx.register(IP_A, None, &body).await;
	assert_eq!(response.status, StatusCode::BAD_REQUEST);
	assert_eq!(response.json()["error"], "invalid_redirect_uri");
}

// FR-014: un software_statement → 400 invalid_software_statement
#[tokio::test]
async fn fr014_a_software_statement_is_invalid_software_statement() {
	let fx = HttpFixture::new();
	let body = web_body_with(json!({"software_statement": "eyJhbGciOiJub25lIn0.e30."}));
	let response = fx.register(IP_A, None, &body).await;
	assert_eq!(response.status, StatusCode::BAD_REQUEST);
	assert_eq!(response.json()["error"], "invalid_software_statement");
}

// FR-092: un jwks_uri inaccesible → 400 invalid_client_metadata
#[tokio::test]
async fn fr092_an_unreachable_jwks_uri_is_invalid_client_metadata() {
	let fx = HttpFixture::new();
	fx.jwks.set_unreachable("https://bot.ejemplo.co/jwks.json");
	let body = json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"jwks_uri": "https://bot.ejemplo.co/jwks.json",
		"redirect_uris": ["https://panel.ejemplo.co/callback"],
	});
	let response = fx.register(IP_A, None, &body).await;
	assert_eq!(
		response.status,
		StatusCode::BAD_REQUEST,
		"{}",
		response.text()
	);
	assert_eq!(response.json()["error"], "invalid_client_metadata");
}

// FR-010: un initial access token inválido → 401 con WWW-Authenticate y cuerpo genérico
#[tokio::test]
async fn fr010_an_invalid_initial_access_token_is_401_invalid_token() {
	let fx = HttpFixture::new();
	let response = fx
		.register(IP_A, Some("token-que-no-existe"), &native_body())
		.await;
	assert_eq!(response.status, StatusCode::UNAUTHORIZED);
	assert_eq!(
		response.header("www-authenticate"),
		Some(WWW_AUTHENTICATE_INVALID_TOKEN)
	);
	assert_eq!(response.json(), json!({"error": "invalid_token"}));
	response.assert_not_cacheable();
}

// FR-067: en /register/* los fallos de token son indistinguibles
#[tokio::test]
async fn fr067_every_registration_token_failure_looks_the_same() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let (other_id, other_token) = fx.registered(common::IP_B, &web_body()).await;
	let path = format!("/register/{client_id}");

	let responses = [
		fx.get(&path).send().await,
		fx.get(&path).bearer("nada").send().await,
		fx.get(&path).bearer(&other_token).send().await,
		fx.get(&format!("/register/{}", common::OTHER_CLIENT_ID))
			.bearer(&other_token)
			.send()
			.await,
		fx.get("/register/no-es-un-client-id")
			.bearer(&other_token)
			.send()
			.await,
		fx.put(&path).bearer("nada").json(&web_body()).send().await,
		fx.delete(&path).bearer("nada").send().await,
	];
	assert_ne!(client_id, other_id);
	for response in responses {
		assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
		assert_eq!(
			response.header("www-authenticate"),
			Some(WWW_AUTHENTICATE_INVALID_TOKEN)
		);
		assert_eq!(response.json(), json!({"error": "invalid_token"}));
		response.assert_not_cacheable();
	}
}

// FR-070 / D-11: en /admin/* sin autenticar → 401 {"error":"unauthorized"}
#[tokio::test]
async fn fr070_the_admin_api_answers_401_unauthorized() {
	let fx = HttpFixture::new();
	for header in [None, Some("Bearer incorrecto"), Some("Basic abc")] {
		let mut request = fx.get("/admin/clients");
		if let Some(value) = header {
			request = request.header("Authorization", value);
		}
		let response = request.send().await;
		assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{header:?}");
		assert_eq!(response.json(), json!({"error": "unauthorized"}));
		assert!(response.header("www-authenticate").is_some());
		response.assert_not_cacheable();
	}
}

// D-11: Forbidden → 403 access_denied
#[tokio::test]
async fn d11_forbidden_is_403_access_denied() {
	let fx = HttpFixture::new();
	let response = fx
		.get("/admin/clients")
		.header("Authorization", USER_AUTH)
		.send()
		.await;
	assert_eq!(response.status, StatusCode::FORBIDDEN);
	assert_eq!(response.json()["error"], "access_denied");
}

// D-11: inexistente → 404 y transición inválida → 409
#[tokio::test]
async fn d11_not_found_is_404_and_conflict_is_409() {
	let fx = HttpFixture::new();
	let missing = fx
		.get(&format!("/admin/clients/{}", common::OTHER_CLIENT_ID))
		.admin()
		.send()
		.await;
	assert_eq!(missing.status, StatusCode::NOT_FOUND);
	assert_eq!(missing.json()["error"], "not_found");
	let malformed = fx.get("/admin/clients/xx").admin().send().await;
	assert_eq!(malformed.status, StatusCode::NOT_FOUND);
	let token = fx
		.delete("/admin/initial-access-tokens/no-existe")
		.admin()
		.send()
		.await;
	assert_eq!(token.status, StatusCode::NOT_FOUND);

	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&client_id, "suspend").await;
	let again = fx
		.post(&format!("/admin/clients/{client_id}/suspend"))
		.admin()
		.send()
		.await;
	assert_eq!(again.status, StatusCode::CONFLICT);
	assert_eq!(again.json()["error"], "conflict");
	again.assert_not_cacheable();
}

// SPEC sección 13: fallo de almacenamiento → 503 con cuerpo genérico
#[tokio::test]
async fn a_storage_failure_is_503_without_internal_details() {
	let fx = HttpFixture::new();
	fx.store.fail_next_commit();
	let response = fx.register(IP_A, None, &native_body()).await;
	assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
	let json = response.json();
	assert_eq!(json["error"], "temporarily_unavailable");
	let text = response.text();
	for internal in ["commit", "memoria", "almacén", "unavailable:"] {
		assert!(!text.contains(internal), "{internal} en {text}");
	}
	response.assert_not_cacheable();
	assert_eq!(fx.store_client_count().await, 0);
}

// NFR-003: los mensajes de error no reflejan secretos ni tokens
#[tokio::test]
async fn nfr003_error_messages_never_reflect_secrets_or_tokens() {
	let fx = HttpFixture::new();
	let (client_id, token) = fx.registered(IP_A, &web_body()).await;
	let path = format!("/register/{client_id}");
	let secret = "secreto-ajeno-que-no-debe-salir";

	// `client_secret` que no coincide (FR-060).
	let body = web_body_with(json!({"client_secret": secret, "client_id": client_id}));
	let response = fx.put(&path).bearer(&token).json(&body).send().await;
	assert_eq!(
		response.status,
		StatusCode::BAD_REQUEST,
		"{}",
		response.text()
	);
	assert!(!response.text().contains(secret), "{}", response.text());

	// Token inválido, token inexistente y administrador inválido.
	let presented = "token-presentado-que-no-debe-salir";
	let responses = [
		fx.get(&path).bearer(presented).send().await,
		fx.register(IP_A, Some(presented), &native_body()).await,
		fx.get("/admin/clients").bearer(presented).send().await,
	];
	for response in responses {
		assert!(!response.text().contains(presented), "{}", response.text());
		assert!(
			!response
				.headers
				.values()
				.any(|value| value.to_str().is_ok_and(|v| v.contains(presented)))
		);
	}
}

// Respuestas de enrutado (ruta desconocida, método no permitido) también sin caché
#[tokio::test]
async fn routing_errors_are_not_cacheable_either() {
	let fx = HttpFixture::new();
	let unknown = fx.get("/no-existe").send().await;
	assert_eq!(unknown.status, StatusCode::NOT_FOUND);
	unknown.assert_not_cacheable();
	let wrong_method = fx.get("/register").send().await;
	assert_eq!(wrong_method.status, StatusCode::METHOD_NOT_ALLOWED);
	wrong_method.assert_not_cacheable();
}
