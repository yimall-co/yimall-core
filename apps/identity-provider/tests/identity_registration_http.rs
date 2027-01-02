//! Rutas públicas del alta (decisiones 9 y 10 del ODD): `POST
//! /accounts/register`, `/accounts/verify-email` y `/accounts/resend-code`
//! sobre el router real, almacenamiento en memoria, reloj manual y buzón de
//! desarrollo. La IP sale del socket (`ConnectInfo`), nunca de cabeceras.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use backends::MemoryBackend;
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::application::LegalDocuments;
use identity_provider::identity_and_accounts::domain::AccountState;
use identity_provider::identity_and_accounts::interface::http::{
	REGISTRATION_COOKIE, build_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	text: String,
}

impl Reply {
	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or(Value::Null)
	}

	/// Valor de la cookie de registro que fija la respuesta.
	fn cookie(&self) -> Option<String> {
		self.headers
			.get_all(header::SET_COOKIE)
			.iter()
			.filter_map(|v| v.to_str().ok())
			.find_map(|line| {
				line.strip_prefix(&format!("{REGISTRATION_COOKIE}="))
					.map(|rest| rest.split(';').next().unwrap_or("").to_owned())
			})
	}

	fn set_cookie_line(&self) -> String {
		self.headers
			.get(header::SET_COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or("")
			.to_owned()
	}
}

struct Client {
	harness: Harness,
	router: Router,
}

impl Client {
	fn new() -> Self {
		let harness = Harness::new(MemoryBackend::new().uow());
		let router = build_router(harness.adapters.http_state());
		Self { harness, router }
	}

	async fn send(
		&self,
		uri: &str,
		body: &str,
		cookie: Option<&str>,
		socket: Option<&str>,
		extra: &[(&str, &str)],
	) -> Reply {
		let mut builder = Request::builder()
			.method(Method::POST)
			.uri(uri)
			.header(header::CONTENT_TYPE, "application/json");
		if let Some(cookie) = cookie {
			builder = builder.header(header::COOKIE, format!("{REGISTRATION_COOKIE}={cookie}"));
		}
		for (name, value) in extra {
			builder = builder.header(*name, *value);
		}
		let mut request = builder.body(Body::from(body.to_owned())).unwrap();
		if let Some(socket) = socket {
			let addr: SocketAddr = socket.parse().unwrap();
			request.extensions_mut().insert(ConnectInfo(addr));
		}
		self.reply(request).await
	}

	async fn reply(&self, request: Request<Body>) -> Reply {
		let response = self.router.clone().oneshot(request).await.unwrap();
		let (parts, body) = response.into_parts();
		let bytes = body.collect().await.unwrap().to_bytes();
		Reply {
			status: parts.status,
			headers: parts.headers,
			text: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn register(&self, body: &Value, socket: &str) -> Reply {
		self.send(
			"/accounts/register",
			&body.to_string(),
			None,
			Some(socket),
			&[],
		)
		.await
	}
}

const SOCKET: &str = "203.0.113.7:4000";

fn valid_body(email: &str) -> Value {
	json!({
		"email": email,
		"given_name": "Ana",
		"family_name": "Gómez",
		"birth_date": "1990-01-01",
		"password": PASSWORD,
		"alias": "ana.gomez",
		"accept_terms": true,
	})
}

// US-001 + decisión 10 + FR-035/FR-108: 202, cookie y cabeceras comunes
#[tokio::test]
async fn a_valid_registration_answers_202_with_the_registration_cookie() {
	let client = Client::new();
	let reply = client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	assert_eq!(reply.status, StatusCode::ACCEPTED);
	assert_eq!(reply.json(), json!({"status": "verification_required"}));
	let line = reply.set_cookie_line();
	for attribute in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/accounts"] {
		assert!(line.contains(attribute), "{attribute}: {line}");
	}
	assert!(line.starts_with(&format!("{REGISTRATION_COOKIE}=")));
	assert_eq!(reply.cookie().unwrap().len(), 43);
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
	assert_eq!(client.harness.codes_to("ana@yimall.co").len(), 1);
}

// BR-006: «ve la misma pantalla que en un alta nueva» (también la cookie)
#[tokio::test]
async fn an_existing_email_gets_the_same_response_as_a_new_one() {
	let client = Client::new();
	let fresh = client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	let existing = client
		.register(&valid_body("ana@yimall.co"), "203.0.113.8:1")
		.await;
	// «ana» ya es una pendiente por autorregistro (se reemplaza); con una
	// activa se ve igual:
	let code = client.harness.last_code("ana@yimall.co");
	client
		.send(
			"/accounts/verify-email",
			&json!({"code": code}).to_string(),
			existing.cookie().as_deref(),
			None,
			&[],
		)
		.await;
	// con otro alias: el de la cuenta activa seguiría ocupado (FR-016)
	let mut other_alias = valid_body("ana@yimall.co");
	other_alias["alias"] = json!("otro.alias");
	let on_active = client.register(&other_alias, "203.0.113.9:1").await;
	for reply in [&existing, &on_active] {
		assert_eq!(reply.status, fresh.status);
		assert_eq!(reply.text, fresh.text);
		assert_eq!(
			reply.set_cookie_line().split_once(';').unwrap().1,
			fresh.set_cookie_line().split_once(';').unwrap().1,
			"mismos atributos de cookie"
		);
		assert_ne!(reply.cookie(), fresh.cookie(), "un token distinto cada vez");
	}
	assert_eq!(
		client.harness.notices_to("ana@yimall.co"),
		1,
		"el dueño recibe el aviso"
	);
}

// NFR-008: ninguna respuesta repite secretos
#[tokio::test]
async fn no_response_echoes_passwords_codes_or_tokens() {
	let client = Client::new();
	let accepted = client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	let token = accepted.cookie().unwrap();
	let code = client.harness.last_code("ana@yimall.co");
	let mut invalid = valid_body("sin-arroba");
	invalid["password"] = json!("Secreta-ZZ-1!");
	let replies = [
		accepted,
		client.register(&invalid, SOCKET).await,
		client
			.send(
				"/accounts/verify-email",
				&json!({"code": "000000"}).to_string(),
				Some(&token),
				None,
				&[],
			)
			.await,
		client
			.send("/accounts/resend-code", "{}", Some(&token), None, &[])
			.await,
	];
	for reply in &replies {
		let everything = format!("{:?}{}", reply.headers, reply.text);
		assert!(!reply.text.contains(PASSWORD) && !reply.text.contains("Secreta-ZZ-1!"));
		assert!(!reply.text.contains(&code) && !reply.text.contains(&token));
		assert!(!everything.contains("sin-arroba"), "no repite lo recibido");
	}
}

// FR-013, FR-014, FR-016: 422 con cada campo y regla, sin los valores
#[tokio::test]
async fn invalid_data_answers_422_with_each_field_and_rule() {
	let client = Client::new();
	let body = json!({
		"email": "sin-arroba",
		"given_name": "",
		"family_name": "Gómez",
		"birth_date": "2999-01-01",
		"password": "corta",
		"alias": "ab",
		"accept_terms": false,
	});
	let reply = client.register(&body, SOCKET).await;
	assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
	let json = reply.json();
	assert_eq!(json["error"], "invalid_request");
	let fields: Vec<(String, String)> = json["fields"]
		.as_array()
		.unwrap()
		.iter()
		.map(|f| {
			(
				f["field"].as_str().unwrap().into(),
				f["rule"].as_str().unwrap().into(),
			)
		})
		.collect();
	for expected in [
		("email", "invalid_format"),
		("given_name", "required"),
		("birth_date", "underage"),
		("alias", "too_short"),
		("accept_terms", "required"),
		("password", "length"),
	] {
		assert!(
			fields.contains(&(expected.0.into(), expected.1.into())),
			"{expected:?} en {fields:?}"
		);
	}
	assert!(
		reply.set_cookie_line().is_empty(),
		"un alta rechazada no fija cookie"
	);
	assert!(client.harness.mail.sent().is_empty());
}

#[tokio::test]
async fn a_taken_alias_is_reported_as_taken() {
	let client = Client::new();
	client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	let reply = client
		.register(&valid_body("luis@yimall.co"), "203.0.113.8:1")
		.await;
	assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
	assert_eq!(
		reply.json()["fields"],
		json!([{"field": "alias", "rule": "taken"}])
	);
}

// FR-012: 429 con Retry-After, la IP es la del socket y no la de las cabeceras
#[tokio::test]
async fn the_eleventh_registration_from_a_socket_is_429_with_retry_after() {
	let client = Client::new();
	for index in 0..10 {
		let spoof = format!("198.51.100.{index}");
		let reply = client
			.send(
				"/accounts/register",
				&valid_body(&format!("u{index}@yimall.co"))
					.as_object()
					.map(|o| {
						let mut o = o.clone();
						o.remove("alias");
						Value::Object(o).to_string()
					})
					.unwrap(),
				None,
				Some(SOCKET),
				&[
					("x-forwarded-for", &spoof),
					("forwarded", &format!("for={spoof}")),
				],
			)
			.await;
		assert_eq!(reply.status, StatusCode::ACCEPTED, "{index}");
		client.harness.advance(1);
	}
	let limited = client
		.send(
			"/accounts/register",
			&valid_body("otro@yimall.co").to_string(),
			None,
			Some(SOCKET),
			&[("x-forwarded-for", "192.0.2.200")],
		)
		.await;
	assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(limited.headers[header::RETRY_AFTER], "3590");
	assert_eq!(limited.json()["error"], "too_many_requests");
	assert!(limited.cookie().is_none());
	assert!(client.harness.account("otro@yimall.co").await.is_none());
}

// Sin IP de socket no se puede limitar: falla cerrado
#[tokio::test]
async fn a_request_without_a_socket_address_is_refused() {
	let client = Client::new();
	let reply = client
		.send(
			"/accounts/register",
			&valid_body("ana@yimall.co").to_string(),
			None,
			None,
			&[],
		)
		.await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(reply.json()["error"], "temporarily_unavailable");
	assert!(client.harness.account("ana@yimall.co").await.is_none());
}

// Validación del cuerpo: tipo de contenido, JSON, tipos y tamaño
#[tokio::test]
async fn malformed_bodies_are_rejected_with_the_standard_error() {
	let client = Client::new();
	let plain = Request::builder()
		.method(Method::POST)
		.uri("/accounts/register")
		.header(header::CONTENT_TYPE, "text/plain")
		.body(Body::from("{}"))
		.unwrap();
	let reply = client.reply(plain).await;
	assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
	assert_eq!(reply.json()["error"], "invalid_request");

	for body in ["no es json", "[1,2]", "42"] {
		let reply = client
			.send("/accounts/register", body, None, Some(SOCKET), &[])
			.await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
	}
	for body in [
		json!({"email": 5}),
		json!({"password": ["x"]}),
		json!({"accept_terms": "si"}),
		json!({"alias": 3}),
	] {
		let reply = client.register(&body, SOCKET).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
		assert!(!reply.text.contains('5') || reply.json()["error"] == "invalid_request");
	}

	let huge = format!("{{\"email\":\"{}\"}}", "a".repeat(70 * 1024));
	let reply = client
		.send("/accounts/register", &huge, None, Some(SOCKET), &[])
		.await;
	assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
	assert_eq!(reply.json()["error"], "invalid_request");
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
}

// US-002: FR-004 + FR-005 + FR-006 por HTTP
#[tokio::test]
async fn verifying_the_email_requires_the_registration_cookie_and_has_one_rejection() {
	let client = Client::new();
	let registered = client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	let token = registered.cookie().unwrap();
	let code = client.harness.last_code("ana@yimall.co");
	let verify = |cookie: Option<String>, code: String| {
		let client = &client;
		async move {
			client
				.send(
					"/accounts/verify-email",
					&json!({"code": code}).to_string(),
					cookie.as_deref(),
					None,
					&[],
				)
				.await
		}
	};

	let no_cookie = verify(None, code.clone()).await;
	let other_browser = verify(Some("A".repeat(43)), code.clone()).await;
	let wrong = verify(
		Some(token.clone()),
		if code == "000000" {
			"000001".into()
		} else {
			"000000".into()
		},
	)
	.await;
	for reply in [&no_cookie, &other_browser, &wrong] {
		assert_eq!(reply.status, StatusCode::BAD_REQUEST);
		assert_eq!(reply.json()["error"], "invalid_code");
		assert_eq!(
			reply.text, no_cookie.text,
			"el mismo mensaje en todos los casos"
		);
	}
	assert_eq!(
		client
			.harness
			.account("ana@yimall.co")
			.await
			.unwrap()
			.state(),
		AccountState::Pending
	);

	let ok = verify(Some(token.clone()), code.clone()).await;
	assert_eq!(ok.status, StatusCode::OK);
	assert_eq!(ok.json(), json!({"status": "verified"}));
	assert!(
		ok.set_cookie_line().contains("Max-Age=0"),
		"se borra la cookie"
	);
	assert_eq!(
		client
			.harness
			.account("ana@yimall.co")
			.await
			.unwrap()
			.state(),
		AccountState::Active
	);
	// un solo uso
	assert_eq!(
		verify(Some(token), code).await.status,
		StatusCode::BAD_REQUEST
	);
}

// US-002 @FR-007 @FR-008: la misma pantalla, se envíe o no
#[tokio::test]
async fn resending_always_shows_the_same_screen() {
	let client = Client::new();
	let registered = client.register(&valid_body("ana@yimall.co"), SOCKET).await;
	let token = registered.cookie().unwrap();
	let without = client
		.send("/accounts/resend-code", "", None, None, &[])
		.await;
	assert_eq!(without.status, StatusCode::ACCEPTED);
	assert_eq!(client.harness.codes_to("ana@yimall.co").len(), 1);
	let first = client
		.send("/accounts/resend-code", "", Some(&token), None, &[])
		.await;
	let second = client
		.send("/accounts/resend-code", "", Some(&token), None, &[])
		.await;
	let limited = client
		.send("/accounts/resend-code", "", Some(&token), None, &[])
		.await;
	for reply in [&first, &second, &limited] {
		assert_eq!(reply.status, StatusCode::ACCEPTED);
		assert_eq!(reply.text, without.text);
	}
	assert_eq!(
		client.harness.codes_to("ana@yimall.co").len(),
		3,
		"el cuarto no sale"
	);
}

// Cabeceras en los errores de método y rutas desconocidas
#[tokio::test]
async fn other_methods_do_not_reach_the_handlers_and_keep_the_headers() {
	let client = Client::new();
	let get = Request::builder()
		.method(Method::GET)
		.uri("/accounts/register")
		.body(Body::empty())
		.unwrap();
	let reply = client.reply(get).await;
	assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
}

// US-026 (FR-142): the registration links what the visitor accepts
#[tokio::test]
async fn the_current_terms_are_public() {
	let harness = Harness::new(MemoryBackend::new().uow());
	let adapters = harness
		.adapters
		.clone()
		.with_legal_documents(LegalDocuments {
			terms_url: Some("https://yimall.co/legal/terms".into()),
			data_policy_url: None,
		});
	let client = Client {
		router: build_router(adapters.http_state()),
		harness,
	};
	let request = Request::builder()
		.uri("/accounts/terms")
		.body(Body::empty())
		.unwrap();
	let reply = client.reply(request).await;
	assert_eq!(reply.status, StatusCode::OK);
	let body: Value = serde_json::from_str(&reply.text).unwrap();
	assert_eq!(
		body,
		json!({
			"terms": {"version": "2026-12", "url": "https://yimall.co/legal/terms"},
			"data_policy": {"version": "2026-12", "url": null},
		})
	);
}
