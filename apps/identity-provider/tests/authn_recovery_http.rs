//! HTTP surface of the password recovery (`/authn/requests/{id}/recovery*`):
//! CSRF and Origin (NFR-011), the same answer for every identifier (FR-059),
//! the recovery handle only in a strict cookie, status mapping and secrets
//! never echoed (NFR-007). In memory only: the flows are covered by
//! `authn_recovery.rs`. Route and field names are provisional (decision 14).

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use backends::MemoryBackend;
use harness::{ANA, ANA_PASSWORD, FakeState, FlowHarness, TOTP_CODE};
use http_body_util::BodyExt;
use identity_provider::authentication::application::ports::FactorKind;
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const ORIGIN: &str = "https://idp.yimall.co";
const PEER: &str = "203.0.113.5:44321";
const NEW_PASSWORD: &str = "Camion#2027";

struct Api {
	h: FlowHarness,
	router: Router,
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	body: Value,
	raw: String,
}

impl Reply {
	fn cookie(&self, name: &str) -> Option<String> {
		self.headers
			.get_all(header::SET_COOKIE)
			.iter()
			.map(|v| v.to_str().unwrap().to_owned())
			.find(|c| c.starts_with(&format!("{name}=")))
	}
}

struct Client {
	cookies: String,
	token: String,
}

impl Client {
	fn with(&self, cookie: &str) -> Client {
		Client {
			cookies: format!("{}; {cookie}", self.cookies),
			token: self.token.clone(),
		}
	}
}

fn pair(reply: &Reply, name: &str) -> String {
	reply
		.cookie(name)
		.expect(name)
		.split(';')
		.next()
		.unwrap()
		.to_owned()
}

impl Api {
	fn new() -> Self {
		let h = FlowHarness::new(MemoryBackend::new().stores());
		let state = AuthnHttpState::new(
			h.flow.clone(),
			h.second_factor.clone(),
			AllowedOrigin::from_issuer(ORIGIN).unwrap(),
		)
		.with_recovery(h.recovery.clone());
		Self {
			router: build_router(state),
			h,
		}
	}

	async fn send(&self, request: Request<Body>) -> Reply {
		let mut request = request;
		let addr: SocketAddr = PEER.parse().unwrap();
		request.extensions_mut().insert(ConnectInfo(addr));
		let response = self.router.clone().oneshot(request).await.unwrap();
		// The recovery mails after answering.
		self.h.recovery.finish_deliveries().await;
		let status = response.status();
		let headers = response.headers().clone();
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		let raw = String::from_utf8_lossy(&bytes).into_owned();
		Reply {
			status,
			headers,
			body: serde_json::from_str(&raw).unwrap_or(Value::Null),
			raw,
		}
	}

	async fn session(&self) -> Client {
		let reply = self
			.send(
				Request::builder()
					.uri("/authn/csrf")
					.body(Body::empty())
					.unwrap(),
			)
			.await;
		assert_eq!(reply.status, StatusCode::OK);
		Client {
			cookies: format!(
				"{}; {}",
				pair(&reply, "__Host-idp_browser"),
				pair(&reply, "__Host-idp_csrf")
			),
			token: reply.body["csrf_token"].as_str().unwrap().to_owned(),
		}
	}

	fn builder(&self, client: &Client, path: &str) -> axum::http::request::Builder {
		Request::builder()
			.method("POST")
			.uri(path)
			.header(header::ORIGIN, ORIGIN)
			.header(header::COOKIE, &client.cookies)
			.header("x-csrf-token", &client.token)
			.header(header::CONTENT_TYPE, "application/json")
	}

	async fn post(&self, client: &Client, path: &str, body: &Value) -> Reply {
		self.send(
			self.builder(client, path)
				.body(Body::from(body.to_string()))
				.unwrap(),
		)
		.await
	}

	async fn ask(&self, client: &Client, request: &str, who: &str) -> Reply {
		self.post(
			client,
			&path(request, "recovery"),
			&json!({"identifier": who}),
		)
		.await
	}

	async fn send_code(&self, client: &Client, request: &str, who: &str, raw: &str) -> Reply {
		self.post(
			client,
			&path(request, "recovery/code"),
			&json!({"identifier": who, "code": raw}),
		)
		.await
	}

	/// Asks and verifies the mailed code: the client now carries the handle.
	async fn recovering(&self, request: &str, who: &str) -> (Client, Reply) {
		let client = self.session().await;
		self.h.request(request, "");
		assert_eq!(self.ask(&client, request, who).await.status, StatusCode::OK);
		let raw = self.h.last_code(who);
		let reply = self.send_code(&client, request, who, &raw).await;
		assert_eq!(reply.status, StatusCode::OK, "{}", reply.raw);
		let handle = pair(&reply, "__Host-idp_recovery");
		(client.with(&handle), reply)
	}
}

fn path(request: &str, tail: &str) -> String {
	format!("/authn/requests/{request}/{tail}")
}

// FR-059, BR-012: the same status and body for every identifier
#[tokio::test]
async fn the_request_answers_alike_for_known_unknown_and_malformed_identifiers() {
	let api = Api::new();
	api.h
		.identity
		.add("baja@yimall.co", "Camion#2026", FakeState::Inactive, false);
	api.h.request("req-1", "");
	let client = api.session().await;
	let mut replies = Vec::new();
	for who in [
		ANA,
		"nadie@yimall.co",
		"baja@yimall.co",
		"",
		"no-es-un-correo",
	] {
		replies.push(api.ask(&client, "req-1", who).await);
	}
	for reply in &replies {
		assert_eq!(reply.status, StatusCode::OK, "{}", reply.raw);
		assert_eq!(reply.body, replies[0].body);
		assert!(reply.cookie("__Host-idp_recovery").is_none());
	}
	assert_eq!(replies[0].body["action"], "recovery_code_requested");
	assert_eq!(api.h.mail.sent().len(), 1);
	// no secret and no echo of what was typed
	assert!(!replies[0].raw.contains("nadie@yimall.co"));
}

// NFR-011: no CSRF token, wrong token or foreign Origin: refused, nothing sent
#[tokio::test]
async fn csrf_and_origin_are_required_on_every_post() {
	let api = Api::new();
	api.h.request("req-1", "");
	let client = api.session().await;
	let body = json!({"identifier": ANA});
	for tail in [
		"recovery",
		"recovery/code",
		"recovery/second-factor",
		"recovery/second-factor/email-code",
		"recovery/password",
	] {
		let uri = path("req-1", tail);
		let no_token = Request::builder()
			.method("POST")
			.uri(&uri)
			.header(header::ORIGIN, ORIGIN)
			.header(header::COOKIE, &client.cookies)
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(body.to_string()))
			.unwrap();
		assert_eq!(
			api.send(no_token).await.status,
			StatusCode::FORBIDDEN,
			"{tail}"
		);
		let foreign = api
			.builder(&client, &uri)
			.header(header::ORIGIN, "https://evil.example")
			.body(Body::from(body.to_string()))
			.unwrap();
		// the later Origin header does not replace the first: build anew
		let foreign = {
			let (mut parts, b) = foreign.into_parts();
			parts
				.headers
				.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
			Request::from_parts(parts, b)
		};
		assert_eq!(
			api.send(foreign).await.status,
			StatusCode::FORBIDDEN,
			"{tail}"
		);
	}
	assert!(api.h.mail.sent().is_empty());
}

// FR-059: the handle goes in a strict cookie, never in the body
#[tokio::test]
async fn the_right_code_sets_a_strict_recovery_cookie_and_no_handle_in_the_body() {
	let api = Api::new();
	let (_, reply) = api.recovering("req-1", ANA).await;
	assert_eq!(reply.body, json!({"action": "new_password"}));
	let cookie = reply.cookie("__Host-idp_recovery").unwrap();
	for part in [
		"HttpOnly",
		"Secure",
		"SameSite=Strict",
		"Path=/",
		"Max-Age=600",
	] {
		assert!(cookie.contains(part), "{cookie}");
	}
	assert!(!cookie.contains("Domain"), "{cookie}");
	let value = cookie.split(['=', ';']).nth(1).unwrap();
	assert!(value.len() >= 22);
	assert!(!reply.raw.contains(value));
	assert!(!reply.raw.contains(&api.h.last_code(ANA)));
}

// FR-070: wrong and unknown codes fail alike with 401 and no detail
#[tokio::test]
async fn a_wrong_code_is_a_401_and_does_not_say_why() {
	let api = Api::new();
	api.h.request("req-1", "");
	let client = api.session().await;
	api.ask(&client, "req-1", ANA).await;
	let right = api.h.last_code(ANA);
	let wrong = if right == "000000" {
		"000001"
	} else {
		"000000"
	};
	let a = api.send_code(&client, "req-1", ANA, wrong).await;
	let b = api
		.send_code(&client, "req-1", "nadie@yimall.co", "123456")
		.await;
	for reply in [&a, &b] {
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
		assert_eq!(reply.body["error"], "invalid_code");
		assert!(reply.cookie("__Host-idp_recovery").is_none());
	}
	assert_eq!(a.body, b.body);
	// a missing body field is a rejected code, not a 500
	let missing = api
		.post(
			&client,
			&path("req-1", "recovery/code"),
			&json!({"identifier": ANA}),
		)
		.await;
	assert_eq!(missing.status, StatusCode::UNAUTHORIZED);
}

// FR-071: the tenth failure of the pair is a 429 with the time left
#[tokio::test]
async fn a_blocked_pair_is_a_429() {
	let api = Api::new();
	api.h.request("req-1", "");
	let client = api.session().await;
	for _ in 0..10 {
		api.send_code(&client, "req-1", ANA, "123456").await;
	}
	let reply = api.send_code(&client, "req-1", ANA, "123456").await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert!(reply.headers.get(header::RETRY_AFTER).is_some());
}

// FR-002: unknown request
#[tokio::test]
async fn an_unknown_request_is_a_404() {
	let api = Api::new();
	let client = api.session().await;
	assert_eq!(
		api.ask(&client, "req-gone", ANA).await.status,
		StatusCode::NOT_FOUND
	);
}

// FR-060: the second factor comes first when the account has one
#[tokio::test]
async fn an_account_with_a_factor_goes_through_it_before_the_password() {
	let api = Api::new();
	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let (client, reply) = api.recovering("req-1", ANA).await;
	assert_eq!(reply.body, json!({"action": "second_factor"}));

	let early = api
		.post(
			&client,
			&path("req-1", "recovery/password"),
			&json!({"password": NEW_PASSWORD}),
		)
		.await;
	assert_eq!(early.status, StatusCode::UNAUTHORIZED);
	assert_eq!(early.body["error"], "recovery_expired");

	let options = api
		.send(
			Request::builder()
				.uri(path("req-1", "recovery/second-factor"))
				.header(header::COOKIE, &client.cookies)
				.body(Body::empty())
				.unwrap(),
		)
		.await;
	assert_eq!(options.status, StatusCode::OK, "{}", options.raw);

	let wrong = api
		.post(
			&client,
			&path("req-1", "recovery/second-factor"),
			&json!({"factor": "totp", "code": "000000"}),
		)
		.await;
	assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
	let right = api
		.post(
			&client,
			&path("req-1", "recovery/second-factor"),
			&json!({"factor": "totp", "code": TOTP_CODE}),
		)
		.await;
	assert_eq!(right.status, StatusCode::OK, "{}", right.raw);
	assert_eq!(right.body, json!({"action": "new_password"}));
}

// FR-061 to FR-068: policy, leaked, success with the session cookie
#[tokio::test]
async fn the_password_step_maps_every_outcome() {
	let api = Api::new();
	api.h.probe.leak("Password1!");
	let (client, _) = api.recovering("req-1", ANA).await;
	let url = path("req-1", "recovery/password");

	let weak = api.post(&client, &url, &json!({"password": "abc"})).await;
	assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
	assert_eq!(weak.body["error"], "password_policy");
	assert!(weak.body["rules"].as_array().unwrap().len() >= 3);
	assert!(!weak.raw.contains("abc\""));

	let leaked = api
		.post(&client, &url, &json!({"password": "Password1!"}))
		.await;
	assert_eq!(leaked.status, StatusCode::UNPROCESSABLE_ENTITY);
	assert_eq!(leaked.body["error"], "password_leaked");
	assert!(!leaked.raw.contains("Password1!"));

	let ok = api
		.post(&client, &url, &json!({"password": NEW_PASSWORD}))
		.await;
	assert_eq!(ok.status, StatusCode::OK, "{}", ok.raw);
	assert_eq!(
		ok.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-1"})
	);
	assert!(!ok.raw.contains(NEW_PASSWORD));
	let cleared = ok.cookie("__Host-idp_recovery").unwrap();
	assert!(cleared.contains("Max-Age=0"), "{cleared}");
	let session = ok
		.headers
		.get_all(header::SET_COOKIE)
		.iter()
		.map(|v| v.to_str().unwrap())
		.find(|c| c.starts_with("__Host-idp_session_"))
		.expect("a session cookie");
	for part in ["HttpOnly", "Secure", "SameSite=Lax"] {
		assert!(session.contains(part), "{session}");
	}
	assert!(!session.contains("Max-Age"), "no remember-me: {session}");
	assert_eq!(api.h.identity.password_of(ANA), NEW_PASSWORD);

	// the handle is single use
	let again = api
		.post(&client, &url, &json!({"password": NEW_PASSWORD}))
		.await;
	assert_eq!(again.status, StatusCode::UNAUTHORIZED);
	assert_eq!(again.body["error"], "recovery_expired");
}

// NFR-007: a malformed body or an unreachable owner never echoes input
#[tokio::test]
async fn malformed_bodies_and_outages_do_not_echo_secrets() {
	let api = Api::new();
	let (client, _) = api.recovering("req-1", ANA).await;
	let url = path("req-1", "recovery/password");
	let bad = api
		.send(
			api.builder(&client, &url)
				.body(Body::from("{\"password\": 12"))
				.unwrap(),
		)
		.await;
	assert_eq!(bad.status, StatusCode::BAD_REQUEST);
	let typed = api.post(&client, &url, &json!({"password": 12})).await;
	assert_eq!(typed.status, StatusCode::BAD_REQUEST);

	api.h
		.identity
		.fail_set
		.store(true, std::sync::atomic::Ordering::SeqCst);
	let down = api
		.post(&client, &url, &json!({"password": NEW_PASSWORD}))
		.await;
	assert_eq!(down.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(!down.raw.contains(NEW_PASSWORD));
	let _ = ANA_PASSWORD;
}

// The recovery is optional state: without it the routes answer 503
#[tokio::test]
async fn a_server_without_recovery_answers_503() {
	let h = FlowHarness::new(MemoryBackend::new().stores());
	let state = AuthnHttpState::new(
		h.flow.clone(),
		h.second_factor.clone(),
		AllowedOrigin::from_issuer(ORIGIN).unwrap(),
	);
	let api = Api {
		router: build_router(state),
		h,
	};
	api.h.request("req-1", "");
	let client = api.session().await;
	assert_eq!(
		api.ask(&client, "req-1", ANA).await.status,
		StatusCode::SERVICE_UNAVAILABLE
	);
}
