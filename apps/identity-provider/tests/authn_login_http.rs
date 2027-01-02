//! HTTP surface of the login flow (`/authn`): CSRF and Origin (NFR-011),
//! cookies (NFR-005), status mapping, lockout response (FR-071), client IP
//! from the socket and secrets never echoed (NFR-007). In memory only: the
//! storage is covered by the flow suites.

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

// NFR-005, decision 9, NFR-011
#[tokio::test]
async fn the_csrf_endpoint_sets_host_prefixed_cookies_and_returns_the_token() {
	let api = Api::new();
	let reply = api
		.send(
			Request::builder()
				.uri("/authn/csrf")
				.body(Body::empty())
				.unwrap(),
			Some(PEER),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	let browser = reply.cookie("__Host-idp_browser").expect("browser cookie");
	let csrf = reply.cookie("__Host-idp_csrf").expect("csrf cookie");
	for cookie in [&browser, &csrf] {
		assert!(
			cookie.contains("Secure") && cookie.contains("HttpOnly"),
			"{cookie}"
		);
		assert!(
			cookie.contains("Path=/") && !cookie.contains("Domain"),
			"{cookie}"
		);
	}
	assert!(browser.contains("Max-Age=7776000") && browser.contains("SameSite=Lax"));
	assert!(csrf.contains("SameSite=Strict"));
	let token = reply.body["csrf_token"].as_str().unwrap();
	assert!(token.len() >= 43, "at least 256 bits in base64url");
	assert!(
		csrf.contains(token),
		"double submit: the cookie carries the same token"
	);
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
}

// NFR-011: every state-changing route needs Origin and the token
#[tokio::test]
async fn state_changing_requests_without_origin_or_token_are_forbidden() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let body = json!({"identifier": ANA, "password": ANA_PASSWORD});
	let paths = [
		"/authn/requests/req-1/login",
		"/authn/requests/req-1/resolve",
		"/authn/requests/req-1/cancel",
		"/authn/requests/req-1/account",
		"/authn/requests/req-1/self-registration",
		"/authn/requests/req-1/registration-return",
	];
	for path in paths {
		let build = |origin: Option<&str>, token: Option<&str>, cookies: Option<&str>| {
			let mut builder = Request::builder()
				.method("POST")
				.uri(path)
				.header(header::CONTENT_TYPE, "application/json");
			if let Some(origin) = origin {
				builder = builder.header(header::ORIGIN, origin);
			}
			if let Some(token) = token {
				builder = builder.header("x-csrf-token", token);
			}
			if let Some(cookies) = cookies {
				builder = builder.header(header::COOKIE, cookies);
			}
			builder.body(Body::from(body.to_string())).unwrap()
		};
		let cases = [
			(
				"no origin",
				build(None, Some(&client.token), Some(&client.cookies)),
			),
			(
				"foreign origin",
				build(
					Some("https://evil.example"),
					Some(&client.token),
					Some(&client.cookies),
				),
			),
			(
				"origin with another port",
				build(
					Some("https://idp.yimall.co:8443"),
					Some(&client.token),
					Some(&client.cookies),
				),
			),
			("no token", build(Some(ORIGIN), None, Some(&client.cookies))),
			(
				"wrong token",
				build(Some(ORIGIN), Some(&"A".repeat(43)), Some(&client.cookies)),
			),
			("no cookie", build(Some(ORIGIN), Some(&client.token), None)),
		];
		for (what, request) in cases {
			let reply = api.send(request, Some(PEER)).await;
			assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}: {what}");
			assert_eq!(reply.body["error"], "csrf_invalid", "{path}: {what}");
			assert!(reply.cookie("__Host-idp_session_0").is_none());
		}
	}
	assert_eq!(api.h.identity.calls(), 0, "nothing reached identity");
}

// NFR-005, FR-003, decision 9
#[tokio::test]
async fn a_good_login_sets_the_session_cookie_and_returns_to_authorization() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let reply = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(
		reply.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-1"})
	);
	let session = reply
		.cookie("__Host-idp_session_0")
		.expect("session cookie of the first slot");
	assert!(
		reply.cookie("__Host-idp_session").is_none(),
		"there is no single session cookie any more"
	);
	for part in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
		assert!(session.contains(part), "{session}");
	}
	assert!(
		!session.contains("Domain") && !session.contains("Max-Age"),
		"{session}"
	);
	let value = session.split(['=', ';']).nth(1).unwrap();
	assert!(value.len() >= 43, "at least 128 bits of entropy");
	assert!(
		reply.cookie("__Host-idp_browser").is_none(),
		"the browser already had one"
	);
	assert!(!reply.raw.contains(value) && !reply.raw.contains(ANA_PASSWORD));

	// the remembered session outlives the browser
	let client = api.session().await;
	api.h.request("req-2", "");
	let remembered = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-2/login",
				&json!({"identifier": ANA, "password": ANA_PASSWORD, "remember": true}),
			),
			Some(PEER),
		)
		.await;
	assert!(
		remembered
			.cookie("__Host-idp_session_0")
			.unwrap()
			.contains("Max-Age=2592000")
	);
}

// FR-024, BR-012, NFR-007
#[tokio::test]
async fn a_wrong_password_is_a_generic_401_that_repeats_nothing() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let wrong = api.login(&client, "req-1", ANA, "Secreta#Unica-123").await;
	let missing = api
		.login(&client, "req-1", "nadie@yimall.co", "Secreta#Unica-123")
		.await;
	for reply in [&wrong, &missing] {
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
		assert_eq!(reply.body["error"], "invalid_credentials");
		assert!(!reply.raw.contains("Secreta#Unica-123"));
		assert!(reply.cookie("__Host-idp_session_0").is_none());
	}
	assert_eq!(
		wrong.body, missing.body,
		"an account looks like a missing one"
	);
}

// FR-025, FR-089, FR-002, 404/503 mappings
#[tokio::test]
async fn failures_map_to_their_status_codes() {
	let api = Api::new();
	let client = api.session().await;
	api.h.identity.add(
		"luisa@yimall.co",
		"Ruta#2026",
		harness::FakeState::Inactive,
		false,
	);
	api.h.request("req-1", "");

	let disabled = api
		.login(&client, "req-1", "luisa@yimall.co", "Ruta#2026")
		.await;
	assert_eq!(
		(disabled.status, disabled.body["error"].as_str()),
		(StatusCode::FORBIDDEN, Some("account_disabled"))
	);

	let gone = api.login(&client, "req-nope", ANA, ANA_PASSWORD).await;
	assert_eq!(
		(gone.status, gone.body["error"].as_str()),
		(StatusCode::NOT_FOUND, Some("not_found"))
	);
	let malformed = api.login(&client, "req%20(1)", ANA, ANA_PASSWORD).await;
	assert_eq!(malformed.status, StatusCode::NOT_FOUND);

	api.h.identity.set_down(true);
	let down = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(down.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(down.body["error"], "temporarily_unavailable");
}

// FR-071, BR-011
#[tokio::test]
async fn the_tenth_failure_blocks_with_429_and_retry_after_300() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	for _ in 0..10 {
		let reply = api.login(&client, "req-1", ANA, "mala").await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
	}
	let blocked = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(blocked.headers[header::RETRY_AFTER], "300");
	assert_eq!(blocked.body["error"], "too_many_attempts");
	assert_eq!(blocked.body["retry_after_secs"], 300);
	api.h.advance(120);
	let later = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(
		later.headers[header::RETRY_AFTER],
		"300",
		"the header is fixed (FR-071)"
	);
	assert_eq!(later.body["retry_after_secs"], 180);
	// the other IP is free
	let other = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-1/login",
				&json!({"identifier": ANA, "password": ANA_PASSWORD}),
			),
			Some("198.51.100.7:1000"),
		)
		.await;
	assert_eq!(other.status, StatusCode::OK);
}

// BR-011: the IP is the socket's, never a forwarded header; IPv4-mapped collapse
#[tokio::test]
async fn the_client_ip_comes_from_the_socket_only() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let attempt = |peer: &'static str, forwarded: &'static str| {
		let mut request = api.post(
			&client,
			"/authn/requests/req-1/login",
			&json!({"identifier": ANA, "password": "mala"}),
		);
		request
			.headers_mut()
			.insert("x-forwarded-for", forwarded.parse().unwrap());
		api.send(request, Some(peer))
	};
	// spoofed headers do not move the pair; mapped and plain IPv4 are one IP
	for n in 0..10 {
		let peer = if n % 2 == 0 {
			"203.0.113.5:1"
		} else {
			"[::ffff:203.0.113.5]:2"
		};
		let reply = attempt(
			peer,
			if n % 3 == 0 {
				"198.51.100.1"
			} else {
				"198.51.100.2"
			},
		)
		.await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
	}
	assert_eq!(
		attempt("203.0.113.5:9", "198.51.100.9").await.status,
		StatusCode::TOO_MANY_REQUESTS
	);
	assert_eq!(
		attempt("198.51.100.1:9", "203.0.113.5").await.status,
		StatusCode::UNAUTHORIZED
	);
}

// BR-011 needs the IP: without ConnectInfo the login fails closed
#[tokio::test]
async fn a_request_without_a_socket_address_fails_closed() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let reply = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-1/login",
				&json!({"identifier": ANA, "password": ANA_PASSWORD}),
			),
			None,
		)
		.await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(reply.cookie("__Host-idp_session").is_none());
	assert_eq!(api.h.identity.calls(), 0);
}

// Body rules: JSON only, bounded, typed
#[tokio::test]
async fn bodies_must_be_bounded_typed_json_objects() {
	let api = Api::with_limit(Some(512));
	let client = api.session().await;
	api.h.request("req-1", "");
	let path = "/authn/requests/req-1/login";

	let mut wrong_type = api.post(&client, path, &json!({}));
	wrong_type
		.headers_mut()
		.insert(header::CONTENT_TYPE, "text/plain".parse().unwrap());
	assert_eq!(
		api.send(wrong_type, Some(PEER)).await.status,
		StatusCode::UNSUPPORTED_MEDIA_TYPE
	);

	for body in [
		json!([1]),
		json!("x"),
		json!({"remember": "yes"}),
		json!({"identifier": 5}),
		json!({"close_session": "no-es-un-sid"}),
	] {
		let reply = api.send(api.post(&client, path, &body), Some(PEER)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
		assert_eq!(reply.body["error"], "invalid_request");
	}

	let mut broken = api.post(&client, path, &json!({}));
	*broken.body_mut() = Body::from("{not json");
	assert_eq!(
		api.send(broken, Some(PEER)).await.status,
		StatusCode::BAD_REQUEST
	);

	let huge = json!({"identifier": ANA, "password": "x".repeat(2_000)});
	let reply = api.send(api.post(&client, path, &huge), Some(PEER)).await;
	assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
	assert_eq!(api.h.identity.calls(), 0);
}

// Section 13: a missing identifier or password is a failed attempt, not a format error
#[tokio::test]
async fn a_missing_identifier_or_password_is_a_failed_login() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let reply = api
		.send(
			api.post(&client, "/authn/requests/req-1/login", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
	assert_eq!(api.h.identity.calls(), 0);
}

// US-002 over HTTP: steps and a browser cookie for a browser that has none
#[tokio::test]
async fn resolve_cancel_and_account_choice_answer_the_next_step() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let login = api
		.send(
			api.post(&client, "/authn/requests/req-1/resolve", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(login.status, StatusCode::OK);
	assert_eq!(login.body["action"], "login");
	assert!(login.body["login_hint"].is_null());

	api.h.request("req-none", "none");
	let none = api
		.send(
			api.post(&client, "/authn/requests/req-none/resolve", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(
		none.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-none"})
	);

	let cancel = api
		.send(
			api.post(&client, "/authn/requests/req-1/cancel", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(
		cancel.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-1"})
	);
	// US-021: nothing of the abandoned attempt stays in the browser.
	for name in ["__Host-idp_login", "__Host-idp_recovery"] {
		assert!(
			cancel
				.headers
				.get_all(header::SET_COOKIE)
				.iter()
				.any(|cookie| cookie
					.to_str()
					.unwrap()
					.starts_with(&format!("{name}=; Path=/; Max-Age=0"))),
			"{name}"
		);
	}

	let other = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-1/account",
				&json!({"other": true}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(other.body["action"], "login");
	for body in [
		json!({}),
		json!({"sub": "no"}),
		json!({"sub": "x", "other": true}),
	] {
		let bad = api
			.send(
				api.post(&client, "/authn/requests/req-1/account", &body),
				Some(PEER),
			)
			.await;
		assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{body}");
	}

	// SSO through the cookie of the browser that logged in
	let signed = api.session().await;
	api.h.request("req-2", "");
	let login = api.login(&signed, "req-2", ANA, ANA_PASSWORD).await;
	let signed = signed.with_set_cookie(&login.cookie("__Host-idp_session_0").unwrap());
	api.h.request("req-3", "");
	let sso = api
		.send(
			api.post(&signed, "/authn/requests/req-3/resolve", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(
		sso.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-3"})
	);
	let delivered = api.h.delivered(
		&identity_provider::authentication::application::ports::PendingRequestId::parse("req-3")
			.unwrap(),
	);
	assert_eq!(delivered.len(), 1);

	// the resolution never sets the browser cookie: it locates nothing
	let fresh = api.session().await;
	let only_csrf = Client {
		cookies: fresh.cookies.split("; ").nth(1).unwrap().to_owned(),
		token: fresh.token.clone(),
	};
	api.h.request("req-4", "");
	let reply = api
		.send(
			api.post(&only_csrf, "/authn/requests/req-4/resolve", &json!({})),
			Some(PEER),
		)
		.await;
	assert!(reply.cookie("__Host-idp_browser").is_none());
}

// Decision 12 over HTTP: one cookie per open session; only they authenticate
#[tokio::test]
async fn each_open_session_has_its_own_slot_cookie_and_only_those_authenticate() {
	let api = Api::new();
	let browser = api.session().await;
	api.h.request("req-ana", "");
	let ana = api.login(&browser, "req-ana", ANA, ANA_PASSWORD).await;
	api.h.request("req-luis", "");
	let luis = api.login(&browser, "req-luis", LUIS, LUIS_PASSWORD).await;
	let ana_cookie = ana.cookie("__Host-idp_session_0").expect("slot 0");
	let luis_cookie = luis.cookie("__Host-idp_session_1").expect("slot 1");
	let value_of = |cookie: &str| {
		cookie
			.split(';')
			.next()
			.unwrap()
			.split('=')
			.nth(1)
			.unwrap()
			.to_owned()
	};
	assert_ne!(
		value_of(&ana_cookie),
		value_of(&luis_cookie),
		"one value per session"
	);
	let both = browser
		.with_set_cookie(&ana_cookie)
		.with_set_cookie(&luis_cookie);
	let resolve = |client: &Client, id: &str| {
		api.send(
			api.post(client, &format!("/authn/requests/{id}/resolve"), &json!({})),
			Some(PEER),
		)
	};

	// both slot cookies: the accounts are offered
	api.h.request("r-both", "");
	let reply = resolve(&both, "r-both").await;
	assert_eq!(reply.body["action"], "select_account");
	assert_eq!(reply.body["accounts"].as_array().unwrap().len(), 2);

	// without the browser cookie the slot cookies still authenticate
	let sessions_only = both.only(&["__Host-idp_session_", "__Host-idp_csrf"]);
	api.h.request("r-sessions", "");
	assert_eq!(
		resolve(&sessions_only, "r-sessions").await.body["action"],
		"select_account"
	);
	let luis_only = both.only(&["__Host-idp_session_1", "__Host-idp_csrf"]);
	api.h.request("r-luis", "");
	assert_eq!(
		resolve(&luis_only, "r-luis").await.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/r-luis"})
	);

	// the browser cookie alone authenticates nobody
	let browser_only = both.only(&["__Host-idp_browser", "__Host-idp_csrf"]);
	api.h.request("r-browser", "");
	let reply = resolve(&browser_only, "r-browser").await;
	assert_eq!(reply.body["action"], "login");
	api.h.request("r-silent", "none");
	let silent = resolve(&browser_only, "r-silent").await;
	assert_eq!(
		silent.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/r-silent"})
	);
	let delivered = api.h.delivered(
		&identity_provider::authentication::application::ports::PendingRequestId::parse("r-silent")
			.unwrap(),
	);
	assert!(matches!(
		delivered.as_slice(),
		[
			identity_provider::authentication::application::ports::AuthenticationOutcome::NoUser(
				identity_provider::authentication::application::ports::NoUserResult::LoginRequired
			)
		]
	));

	// a value in the cookie of another slot, or under the old single name, opens nothing
	let value = ana_cookie
		.split(';')
		.next()
		.unwrap()
		.split('=')
		.nth(1)
		.unwrap();
	for (name, what) in [
		("__Host-idp_session_3", "another slot"),
		("__Host-idp_session", "the old single name"),
		("__Host-idp_session_7", "a slot out of range"),
	] {
		let forged = Client {
			cookies: format!("{}; {name}={value}", browser_only.cookies),
			token: browser_only.token.clone(),
		};
		let id = format!("r-forged-{}", name.len());
		api.h.request(&id, "");
		assert_eq!(
			resolve(&forged, &id).await.body["action"],
			"login",
			"{what}"
		);
	}
}

// FR-109: the router adds the common headers also to errors
#[tokio::test]
async fn errors_carry_no_store_and_the_security_headers() {
	let api = Api::new();
	let client = api.session().await;
	let reply = api.login(&client, "req-nope", ANA, ANA_PASSWORD).await;
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert!(reply.headers.contains_key("x-content-type-options"));
}

// FR-093, BR-032: «crear cuenta» hands over with the pending request
#[tokio::test]
async fn the_create_account_link_hands_over_without_creating_a_session() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let reply = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-1/self-registration",
				&json!({}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body, json!({"action": "self_registration"}));
	assert!(
		reply.cookies().is_empty(),
		"the sign-up creates no session (BR-032)"
	);
	let unknown = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-9/self-registration",
				&json!({}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(unknown.status, StatusCode::NOT_FOUND);
	assert_eq!(unknown.body["error"], "not_found");
}

// FR-095, FR-104, BR-032: the way back shows the login of the same request,
// even with `prompt=create`, and never hands over again
#[tokio::test]
async fn coming_back_from_the_registration_shows_the_login_of_the_same_request() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "create");
	// prompt=create hands over (FR-094)
	let first = api
		.send(
			api.post(&client, "/authn/requests/req-1/resolve", &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(first.body["action"], "self_registration");
	let back = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-1/registration-return",
				&json!({}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(back.status, StatusCode::OK);
	assert_eq!(back.body["action"], "login");
	assert_eq!(back.body["login_hint"], Value::Null);
	assert!(back.cookies().is_empty());
	let unknown = api
		.send(
			api.post(
				&client,
				"/authn/requests/req-9/registration-return",
				&json!({}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(unknown.status, StatusCode::NOT_FOUND);
	// the login of that request authenticates as usual
	let login = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(login.body["action"], "return_to_authorization");
}
