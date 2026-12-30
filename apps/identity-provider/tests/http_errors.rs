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

/// BR-022: cuerpo `{error, error_description}` con el código dado.
fn assert_admin_error(response: &common::http::Response, status: StatusCode, code: &str) {
	assert_eq!(response.status, status, "{response:?}");
	let body = response.json();
	assert_eq!(body["error"], code);
	assert!(
		body["error_description"]
			.as_str()
			.is_some_and(|text| !text.is_empty()),
		"{body}"
	);
	assert_eq!(
		body.as_object().map(serde_json::Map::len),
		Some(2),
		"{body}"
	);
	response.assert_not_cacheable();
}

// FR-070, BR-022: en /admin/* sin autenticar → 401 `unauthenticated`
#[tokio::test]
async fn fr070_the_admin_api_answers_401_unauthenticated() {
	let fx = HttpFixture::new();
	for header in [None, Some("Bearer incorrecto"), Some("Basic abc")] {
		let mut request = fx.get("/admin/clients");
		if let Some(value) = header {
			request = request.header("Authorization", value);
		}
		let response = request.send().await;
		assert_admin_error(&response, StatusCode::UNAUTHORIZED, "unauthenticated");
		assert_eq!(response.header("www-authenticate"), Some("Bearer"));
	}
}

// FR-070, BR-022: autenticado sin ser administrador → 403 `forbidden`
#[tokio::test]
async fn fr070_a_non_administrator_is_403_forbidden() {
	let fx = HttpFixture::new();
	let response = fx
		.get("/admin/clients")
		.header("Authorization", USER_AUTH)
		.send()
		.await;
	assert_admin_error(&response, StatusCode::FORBIDDEN, "forbidden");
}

// FR-096, RFC 9470: administrador sin `mfa` → 401 con el reto, sin ejecutar
// la operación
#[tokio::test]
async fn fr096_an_administrator_without_mfa_is_challenged() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let response = fx
		.post(&format!("/admin/clients/{client_id}/suspend"))
		.header("Authorization", common::ADMIN_WITHOUT_MFA_AUTH)
		.send()
		.await;
	assert_admin_error(
		&response,
		StatusCode::UNAUTHORIZED,
		"insufficient_user_authentication",
	);
	assert_eq!(
		response.header("www-authenticate"),
		Some(r#"Bearer error="insufficient_user_authentication", acr_values="mfa""#)
	);
	let detail = fx
		.get(&format!("/admin/clients/{client_id}"))
		.admin()
		.send()
		.await;
	assert_eq!(detail.json()["status"], "active");
}

// BR-022: una solicitud mal formada → 400 `invalid_request`, después de
// autenticar
#[tokio::test]
async fn br022_a_malformed_admin_request_is_400_invalid_request() {
	let fx = HttpFixture::new();
	for (method, path) in [
		("GET", "/admin/clients/%FF"),
		("POST", "/admin/clients/%FF/suspend"),
		("POST", "/admin/clients/%FF/reactivate"),
		("POST", "/admin/clients/%FF/revoke"),
		("POST", "/admin/clients/%FF/promote"),
		("POST", "/admin/clients/%FF/demote"),
		("POST", "/admin/clients/%FF/rotate-secret"),
		("DELETE", "/admin/initial-access-tokens/%FF"),
	] {
		let response = fx.request(method, path).admin().send().await;
		assert_admin_error(&response, StatusCode::BAD_REQUEST, "invalid_request");
		let anonymous = fx.request(method, path).send().await;
		assert_admin_error(&anonymous, StatusCode::UNAUTHORIZED, "unauthenticated");
	}
}

// FR-084, BR-022: rotar el secreto de un cliente sin secreto → 409
// `client_has_no_secret`; de uno suspendido → `invalid_state_transition`
#[tokio::test]
async fn fr084_rotating_a_client_without_a_secret_is_client_has_no_secret() {
	let fx = HttpFixture::new();
	let (public, _) = fx.registered(IP_A, &native_body()).await;
	let path = format!("/admin/clients/{public}/rotate-secret");
	let response = fx.post(&path).admin().send().await;
	assert_admin_error(&response, StatusCode::CONFLICT, "client_has_no_secret");
	fx.admin_action(&public, "revoke").await;
	let response = fx.post(&path).admin().send().await;
	assert_admin_error(&response, StatusCode::CONFLICT, "client_has_no_secret");

	let (web, _) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&web, "suspend").await;
	let response = fx
		.post(&format!("/admin/clients/{web}/rotate-secret"))
		.admin()
		.send()
		.await;
	assert_admin_error(&response, StatusCode::CONFLICT, "invalid_state_transition");
}

// FR-078: un cliente revocado no cambia de estado ni de nivel
#[tokio::test]
async fn fr078_a_revoked_client_rejects_every_change_with_invalid_state_transition() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&client_id, "revoke").await;
	for action in ["suspend", "reactivate", "revoke", "promote", "demote"] {
		let response = fx
			.post(&format!("/admin/clients/{client_id}/{action}"))
			.admin()
			.send()
			.await;
		assert_admin_error(&response, StatusCode::CONFLICT, "invalid_state_transition");
	}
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
	assert_admin_error(&missing, StatusCode::NOT_FOUND, "not_found");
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
	assert_admin_error(&again, StatusCode::CONFLICT, "invalid_state_transition");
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
