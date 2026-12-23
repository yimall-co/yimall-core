//! HTTP surface of the logout (`/authn/logout/*`, US-007): CSRF and Origin
//! (NFR-011), only the cookie of the closed slot is cleared (FR-056), the
//! confirmation and the choice (FR-054, FR-055), the rejection (FR-057) and
//! secrets never echoed (NFR-007). In memory only: the use cases are covered
//! over both storages by `authn_logout.rs`.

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
use harness::{ANA, ANA_PASSWORD, FlowHarness, LUIS, LUIS_PASSWORD};
use http_body_util::BodyExt;
use identity_provider::authentication::application::ports::AuthenticationOutcome;
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const ORIGIN: &str = "https://idp.yimall.co";
const PEER: &str = "203.0.113.5:44321";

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
	fn cookies(&self) -> Vec<String> {
		self.headers
			.get_all(header::SET_COOKIE)
			.iter()
			.map(|v| v.to_str().unwrap().to_owned())
			.collect()
	}
	fn cookie(&self, name: &str) -> Option<String> {
		self.cookies()
			.into_iter()
			.find(|c| c.starts_with(&format!("{name}=")))
	}
}

impl Api {
	fn new() -> Self {
		Self::with_limit(None)
	}

	fn with_limit(limit: Option<usize>) -> Self {
		let h = FlowHarness::new(MemoryBackend::new().stores());
		let mut state = AuthnHttpState::new(
			h.flow.clone(),
			h.second_factor.clone(),
			AllowedOrigin::from_issuer(ORIGIN).unwrap(),
		);
		if let Some(limit) = limit {
			state = state.with_max_body_bytes(limit);
		}
		Self {
			router: build_router(state),
			h,
		}
	}

	async fn send(&self, request: Request<Body>, peer: Option<&str>) -> Reply {
		let mut request = request;
		if let Some(peer) = peer {
			let addr: SocketAddr = peer.parse().unwrap();
			request.extensions_mut().insert(ConnectInfo(addr));
		}
		let response = self.router.clone().oneshot(request).await.unwrap();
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

	/// Fetches the CSRF token and the cookies of a fresh browser.
	async fn session(&self) -> Client {
		let reply = self
			.send(
				Request::builder()
					.uri("/authn/csrf")
					.body(Body::empty())
					.unwrap(),
				Some(PEER),
			)
			.await;
		assert_eq!(reply.status, StatusCode::OK);
		let pair = |name: &str| {
			let line = reply.cookie(name).expect(name);
			line.split(';').next().unwrap().to_owned()
		};
		Client {
			cookies: format!(
				"{}; {}",
				pair("__Host-idp_browser"),
				pair("__Host-idp_csrf")
			),
			token: reply.body["csrf_token"].as_str().unwrap().to_owned(),
		}
	}

	fn post(&self, client: &Client, path: &str, body: &Value) -> Request<Body> {
		Request::builder()
			.method("POST")
			.uri(path)
			.header(header::ORIGIN, ORIGIN)
			.header(header::COOKIE, &client.cookies)
			.header("x-csrf-token", &client.token)
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(body.to_string()))
			.unwrap()
	}

	async fn login(
		&self,
		client: &Client,
		request: &str,
		identifier: &str,
		password: &str,
	) -> Reply {
		self.send(
			self.post(
				client,
				&format!("/authn/requests/{request}/login"),
				&json!({"identifier": identifier, "password": password}),
			),
			Some(PEER),
		)
		.await
	}
}

struct Client {
	cookies: String,
	token: String,
}

impl Client {
	/// The browser stores the cookie of a `Set-Cookie` line (name and value).
	fn with_set_cookie(&self, set_cookie: &str) -> Client {
		let pair = set_cookie.split(';').next().unwrap();
		let name = pair.split('=').next().unwrap();
		let mut cookies: Vec<&str> = self
			.cookies
			.split("; ")
			.filter(|held| !held.starts_with(&format!("{name}=")))
			.collect();
		cookies.push(pair);
		Client {
			cookies: cookies.join("; "),
			token: self.token.clone(),
		}
	}

	/// Only the cookies whose name starts with one of `names`.
	fn only(&self, names: &[&str]) -> Client {
		Client {
			cookies: self
				.cookies
				.split("; ")
				.filter(|held| names.iter().any(|name| held.starts_with(name)))
				.collect::<Vec<_>>()
				.join("; "),
			token: self.token.clone(),
		}
	}
}

impl Api {
	/// A browser signed in as ANA (slot 0) and LUIS (slot 1).
	async fn two_sessions(&self) -> (Client, String, String) {
		let browser = self.session().await;
		let ana_request = self.h.request("req-ana", "");
		let ana = self.login(&browser, "req-ana", ANA, ANA_PASSWORD).await;
		// one second apart: the sessions are listed oldest first
		self.h.advance(1);
		let luis_request = self.h.request("req-luis", "");
		let luis = self.login(&browser, "req-luis", LUIS, LUIS_PASSWORD).await;
		let browser = browser
			.with_set_cookie(&ana.cookie("__Host-idp_session_0").expect("slot 0"))
			.with_set_cookie(&luis.cookie("__Host-idp_session_1").expect("slot 1"));
		let sid_of = |id| match self.h.delivered(id).pop() {
			Some(AuthenticationOutcome::Authenticated(result)) => result.sid.as_str().to_owned(),
			other => panic!("no result delivered: {other:?}"),
		};
		(browser, sid_of(&ana_request), sid_of(&luis_request))
	}

	async fn post_json(&self, client: &Client, path: &str, body: &Value) -> Reply {
		self.send(self.post(client, path, body), Some(PEER)).await
	}
}

// NFR-011: every logout route needs Origin and the token
#[tokio::test]
async fn state_changing_logout_requests_without_origin_or_token_are_forbidden() {
	let api = Api::new();
	let (browser, ana, _) = api.two_sessions().await;
	for path in [
		"/authn/logout/resolve",
		"/authn/logout/confirm",
		"/authn/logout/reject",
	] {
		let cases: [(&str, Request<Body>); 3] = [
			(
				"no origin",
				Request::builder()
					.method("POST")
					.uri(path)
					.header(header::COOKIE, &browser.cookies)
					.header("x-csrf-token", &browser.token)
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(json!({"sid": ana}).to_string()))
					.unwrap(),
			),
			(
				"no token",
				Request::builder()
					.method("POST")
					.uri(path)
					.header(header::ORIGIN, ORIGIN)
					.header(header::COOKIE, &browser.cookies)
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(json!({"sid": ana}).to_string()))
					.unwrap(),
			),
			(
				"foreign origin",
				Request::builder()
					.method("POST")
					.uri(path)
					.header(header::ORIGIN, "https://evil.example")
					.header(header::COOKIE, &browser.cookies)
					.header("x-csrf-token", &browser.token)
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(json!({"sid": ana}).to_string()))
					.unwrap(),
			),
		];
		for (label, request) in cases {
			let reply = api.send(request, Some(PEER)).await;
			assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}: {label}");
			assert_eq!(reply.body["error"], "csrf_invalid", "{path}: {label}");
			assert!(reply.cookies().is_empty(), "{path}: {label}");
		}
	}
	// nothing was closed by the rejected attempts
	assert!(api.h.authorization.closed_notices().is_empty());
	let confirm = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(confirm.body["action"], "select_session");
}

// FR-054, FR-055, BR-015
#[tokio::test]
async fn the_confirmation_shows_the_session_or_asks_to_choose() {
	let api = Api::new();
	let (browser, ana, luis) = api.two_sessions().await;
	let all = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(all.status, StatusCode::OK);
	assert_eq!(all.body["action"], "select_session");
	assert_eq!(
		all.body["sessions"],
		json!([{"sid": ana, "email": ANA}, {"sid": luis, "email": LUIS}])
	);
	let one = api
		.post_json(&browser, "/authn/logout/resolve", &json!({"sid": luis}))
		.await;
	assert_eq!(one.body["action"], "confirm_logout");
	assert_eq!(one.body["session"], json!({"sid": luis, "email": LUIS}));
	let by_email = api
		.post_json(
			&browser,
			"/authn/logout/resolve",
			&json!({"logout_hint": ANA}),
		)
		.await;
	assert_eq!(by_email.body["session"]["sid"], json!(ana));
	let none = api
		.post_json(
			&browser,
			"/authn/logout/resolve",
			&json!({"sub": "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a63"}),
		)
		.await;
	assert_eq!(none.status, StatusCode::OK);
	assert_eq!(none.body["action"], "no_session");
	// asking is not closing
	assert!(api.h.authorization.closed_notices().is_empty());
	// a browser with no cookies has nothing to close
	let anonymous = api.session().await;
	let nothing = api
		.post_json(&anonymous, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(nothing.body["action"], "no_session");
	// the secrets of the cookies are never echoed
	for reply in [&all, &one, &by_email, &none] {
		for cookie in browser.cookies.split("; ") {
			assert!(!reply.raw.contains(&cookie[cookie.find('=').unwrap() + 1..]));
		}
	}
}

// FR-056, FR-052, NFR-005: closes that session and clears only its cookie
#[tokio::test]
async fn confirming_closes_one_session_and_clears_only_the_cookie_of_its_slot() {
	let api = Api::new();
	let (browser, ana, luis) = api.two_sessions().await;
	let reply = api
		.post_json(&browser, "/authn/logout/confirm", &json!({"sid": luis}))
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body, json!({"action": "logged_out"}));
	assert_eq!(
		reply.cookies(),
		["__Host-idp_session_1=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"]
	);
	assert!(reply.cookie("__Host-idp_session_0").is_none());
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		api.h.authorization.closed_notices().len(),
		1,
		"authorization was told"
	);
	// the other session still works: only it is offered now
	let left = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(left.body["action"], "confirm_logout");
	assert_eq!(left.body["session"]["sid"], json!(ana));
	// the closed session opens nothing with the cookie the browser still sent
	let again = api
		.post_json(&browser, "/authn/logout/confirm", &json!({"sid": luis}))
		.await;
	assert_eq!(again.status, StatusCode::BAD_REQUEST);
	assert!(again.cookies().is_empty(), "nothing to clear");
	// and the other slot clears its own cookie
	let last = api
		.post_json(&browser, "/authn/logout/confirm", &json!({"sid": ana}))
		.await;
	assert_eq!(
		last.cookies(),
		["__Host-idp_session_0=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"]
	);
}

// BR-015: a `sid` is not a credential
#[tokio::test]
async fn a_forged_cookie_or_a_foreign_sid_closes_nothing_and_clears_nothing() {
	let api = Api::new();
	let (victim, ana, _) = api.two_sessions().await;
	// another browser signs in as someone else and aims at the victim's sid
	let attacker = api.session().await;
	api.h.request("req-x", "");
	let own = api.login(&attacker, "req-x", LUIS, LUIS_PASSWORD).await;
	let attacker = attacker.with_set_cookie(&own.cookie("__Host-idp_session_0").unwrap());
	let forged = Client {
		cookies: format!(
			"{}; __Host-idp_session_0={}",
			attacker
				.only(&["__Host-idp_browser", "__Host-idp_csrf"])
				.cookies,
			"A".repeat(43)
		),
		token: attacker.token.clone(),
	};
	for client in [&attacker, &forged] {
		let reply = api
			.post_json(client, "/authn/logout/confirm", &json!({"sid": ana}))
			.await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST);
		assert_eq!(reply.body["error"], "invalid_request");
		assert!(reply.cookies().is_empty());
	}
	assert!(api.h.authorization.closed_notices().is_empty());
	let still = api
		.post_json(&victim, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(still.body["action"], "select_session");
	assert_eq!(still.body["sessions"].as_array().unwrap().len(), 2);
}

// FR-057: rejecting closes nothing and the result is `cierre_rechazado`
#[tokio::test]
async fn rejecting_closes_nothing_and_answers_cierre_rechazado() {
	let api = Api::new();
	let (browser, ..) = api.two_sessions().await;
	let reply = api
		.post_json(&browser, "/authn/logout/reject", &json!({}))
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body["action"], "logout_rejected");
	assert_eq!(reply.body["result"], "cierre_rechazado");
	assert!(reply.cookies().is_empty());
	assert!(api.h.authorization.closed_notices().is_empty());
	let left = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(left.body["sessions"].as_array().unwrap().len(), 2);
}

// malformed input is a 400/415, never a closing
#[tokio::test]
async fn malformed_logout_requests_are_rejected_without_closing_anything() {
	let api = Api::new();
	let (browser, ana, _) = api.two_sessions().await;
	for (path, body) in [
		("/authn/logout/confirm", json!({})),
		("/authn/logout/confirm", json!({"sid": "short"})),
		("/authn/logout/confirm", json!({"sid": 7})),
		("/authn/logout/resolve", json!({"sid": "short"})),
		("/authn/logout/resolve", json!({"sub": "u-42"})),
		("/authn/logout/resolve", json!({"logout_hint": 7})),
	] {
		let reply = api.post_json(&browser, path, &body).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path} {body}");
		assert_eq!(reply.body["error"], "invalid_request");
	}
	let not_json = api
		.send(
			Request::builder()
				.method("POST")
				.uri("/authn/logout/confirm")
				.header(header::ORIGIN, ORIGIN)
				.header(header::COOKIE, &browser.cookies)
				.header("x-csrf-token", &browser.token)
				.header(header::CONTENT_TYPE, "text/plain")
				.body(Body::from(format!("sid={ana}")))
				.unwrap(),
			Some(PEER),
		)
		.await;
	assert_eq!(not_json.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
	assert!(api.h.authorization.closed_notices().is_empty());
}

// FR-089: the confirmation fails closed without identity; the closing works
#[tokio::test]
async fn an_unavailable_identity_answers_503_on_the_confirmation_only() {
	let api = Api::new();
	let (browser, ana, _) = api.two_sessions().await;
	api.h.identity.set_down(true);
	let reply = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(reply.body["error"], "temporarily_unavailable");
	let closed = api
		.post_json(&browser, "/authn/logout/confirm", &json!({"sid": ana}))
		.await;
	assert_eq!(closed.status, StatusCode::OK);
}

// FR-056, FR-052: authorization down does not keep the session open
#[tokio::test]
async fn an_unreachable_authorization_still_logs_the_user_out() {
	let api = Api::new();
	let (browser, ana, _) = api.two_sessions().await;
	api.h.authorization.set_down(true);
	let reply = api
		.post_json(&browser, "/authn/logout/confirm", &json!({"sid": ana}))
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.cookies().len(), 1);
	assert!(api.h.authorization.closed_notices().is_empty());
	let left = api
		.post_json(&browser, "/authn/logout/resolve", &json!({}))
		.await;
	assert_eq!(left.body["action"], "confirm_logout", "only LUIS is left");
}
