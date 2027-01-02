//! HTTP surface of the second factor and the enrollment (`/authn`): pending
//! login cookie, CSRF and Origin (NFR-011), status mapping, secrets never
//! echoed (NFR-007). In memory only: the flows are covered by the use case
//! suites.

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
use harness::{ANA, ANA_PASSWORD, ENROLL_CODE, FlowHarness, LUIS, LUIS_PASSWORD, TOTP_CODE};
use http_body_util::BodyExt;
use identity_provider::authentication::application::ports::FactorKind;
use identity_provider::authentication::domain::Acr;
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

	#[allow(dead_code)]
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
	fn with(&self, pending: &str) -> Client {
		Client {
			cookies: format!("{}; {pending}", self.cookies),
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

/// The browser logs in as `ana` and receives the pending login cookie.
async fn logged(api: &Api, request: &str, mfa: bool) -> (Client, Client) {
	let client = api.session().await;
	api.h.request_with(request, |r| {
		if mfa {
			r.acr_values = vec![Acr::Mfa];
		}
	});
	let reply = api.login(&client, request, ANA, ANA_PASSWORD).await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.raw);
	let pending = pair(&reply, "__Host-idp_login");
	let with = client.with(&pending);
	(client, with)
}

fn path(request: &str, tail: &str) -> String {
	format!("/authn/requests/{request}/{tail}")
}

// FR-029: the password step hands the pending login in a cookie, never in the body
#[tokio::test]
async fn the_password_step_sets_a_strict_pending_cookie_and_no_session() {
	let api = Api::new();
	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let client = api.session().await;
	api.h.request("req-1", "");
	let reply = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body, json!({"action": "second_factor"}));
	let cookie = reply.cookie("__Host-idp_login").expect("pending cookie");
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
	assert!(value.len() >= 22, "at least 128 bits");
	assert!(!reply.raw.contains(value), "never in the body");
	assert!(reply.cookie("__Host-idp_session_0").is_none());
	assert!(
		api.h
			.delivered(
				&identity_provider::authentication::application::ports::PendingRequestId::parse(
					"req-1"
				)
				.unwrap()
			)
			.is_empty()
	);
}

// NFR-011: every state-changing route of the new steps needs Origin and token
#[tokio::test]
async fn the_second_factor_routes_require_origin_and_csrf() {
	let api = Api::new();
	api.h
		.identity
		.set_factors(ANA, &[FactorKind::Totp, FactorKind::Email]);
	let (_, client) = logged(&api, "req-1", false).await;
	let body = json!({"factor": "totp", "code": TOTP_CODE});
	for tail in [
		"second-factor",
		"second-factor/email-code",
		"enrollment",
		"enrollment/totp",
		"enrollment/email-code",
	] {
		let build = |origin: Option<&str>, token: Option<&str>| {
			let mut b = Request::builder()
				.method("POST")
				.uri(path("req-1", tail))
				.header(header::CONTENT_TYPE, "application/json")
				.header(header::COOKIE, &client.cookies);
			if let Some(o) = origin {
				b = b.header(header::ORIGIN, o);
			}
			if let Some(t) = token {
				b = b.header("x-csrf-token", t);
			}
			b.body(Body::from(body.to_string())).unwrap()
		};
		for (what, request) in [
			("no origin", build(None, Some(&client.token))),
			(
				"foreign origin",
				build(Some("https://evil.example"), Some(&client.token)),
			),
			("no token", build(Some(ORIGIN), None)),
			("wrong token", build(Some(ORIGIN), Some(&"A".repeat(43)))),
		] {
			let reply = api.send(request, Some(PEER)).await;
			assert_eq!(reply.status, StatusCode::FORBIDDEN, "{tail}: {what}");
			assert_eq!(reply.body["error"], "csrf_invalid");
		}
	}
	assert_eq!(api.h.identity.factor_calls(), 0);
}

// FR-035, FR-038, NFR-005: a good code sets the session cookie, clears the
// pending one and hands control back
#[tokio::test]
async fn a_good_code_sets_the_session_cookie_and_clears_the_pending_one() {
	let api = Api::new();
	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let (_, client) = logged(&api, "req-1", false).await;
	let options = api
		.send(
			Request::builder()
				.uri(path("req-1", "second-factor"))
				.header(header::COOKIE, &client.cookies)
				.body(Body::empty())
				.unwrap(),
			Some(PEER),
		)
		.await;
	assert_eq!(options.status, StatusCode::OK, "{}", options.raw);
	assert_eq!(options.body["factors"], json!(["totp"]));
	let reply = api
		.send(
			api.post(
				&client,
				&path("req-1", "second-factor"),
				&json!({"factor": "totp", "code": TOTP_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.raw);
	assert_eq!(
		reply.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-1"})
	);
	let session = reply
		.cookie("__Host-idp_session_0")
		.expect("session cookie");
	for part in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
		assert!(session.contains(part), "{session}");
	}
	let cleared = reply.cookie("__Host-idp_login").expect("cleared");
	assert!(cleared.contains("Max-Age=0"), "{cleared}");
	let value = session.split(['=', ';']).nth(1).unwrap();
	assert!(!reply.raw.contains(value) && !reply.raw.contains(TOTP_CODE));
	// the handle is single use
	let again = api
		.send(
			api.post(
				&client,
				&path("req-1", "second-factor"),
				&json!({"factor": "totp", "code": TOTP_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(again.status, StatusCode::UNAUTHORIZED);
	assert_eq!(again.body["error"], "login_expired");
}

#[tokio::test]
async fn status_codes_follow_the_error() {
	let api = Api::new();
	api.h
		.identity
		.set_factors(ANA, &[FactorKind::Totp, FactorKind::Email]);
	let (browser, client) = logged(&api, "req-1", false).await;
	let post = |c: &Client, tail: &str, body: Value| api.post(c, &path("req-1", tail), &body);
	// no pending cookie at all
	let none = api
		.send(
			post(
				&browser,
				"second-factor",
				json!({"factor": "totp", "code": "123456"}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(
		(none.status, none.body["error"].as_str()),
		(StatusCode::UNAUTHORIZED, Some("login_expired"))
	);
	// wrong code
	let wrong = api
		.send(
			post(
				&client,
				"second-factor",
				json!({"factor": "totp", "code": "000000"}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(
		(wrong.status, wrong.body["error"].as_str()),
		(StatusCode::UNAUTHORIZED, Some("invalid_code"))
	);
	assert!(!wrong.raw.contains("000000"));
	// unknown factor, malformed body
	let unknown = api
		.send(
			post(
				&client,
				"second-factor",
				json!({"factor": "sms", "code": "1"}),
			),
			Some(PEER),
		)
		.await;
	assert!(
		unknown.status.is_client_error() && unknown.status != StatusCode::FORBIDDEN,
		"{}",
		unknown.raw
	);
	// the mail fails
	api.h
		.fail_mail
		.store(true, std::sync::atomic::Ordering::SeqCst);
	let mail = api
		.send(
			post(&client, "second-factor/email-code", json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(
		(mail.status, mail.body["error"].as_str()),
		(StatusCode::BAD_GATEWAY, Some("code_not_sent"))
	);
	assert_eq!(mail.body["factors"], json!(["totp"]));
	api.h
		.fail_mail
		.store(false, std::sync::atomic::Ordering::SeqCst);
	// the send limit: two more sends fill the three, the next one is refused
	for _ in 0..2 {
		let ok = api
			.send(
				post(&client, "second-factor/email-code", json!({})),
				Some(PEER),
			)
			.await;
		assert_eq!(ok.status, StatusCode::OK, "{}", ok.raw);
	}
	let limited = api
		.send(
			post(&client, "second-factor/email-code", json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(limited.body["error"], "too_many_codes");
	assert!(limited.headers.contains_key(header::RETRY_AFTER));
	assert!(limited.body["retry_at"].is_string() || limited.body["retry_at"].is_number());
	// identity down
	api.h.identity.set_down(true);
	let down = api
		.send(
			post(
				&client,
				"second-factor",
				json!({"factor": "totp", "code": TOTP_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(down.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(down.body["error"], "temporarily_unavailable");
}

// FR-071: a blocked pair gets the same 429 as the password step
#[tokio::test]
async fn failed_codes_block_the_pair_with_retry_after() {
	let api = Api::new();
	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let (_, client) = logged(&api, "req-1", false).await;
	let mut last = None;
	for _ in 0..11 {
		last = Some(
			api.send(
				api.post(
					&client,
					&path("req-1", "second-factor"),
					&json!({"factor": "totp", "code": "000000"}),
				),
				Some(PEER),
			)
			.await,
		);
	}
	let last = last.unwrap();
	assert_eq!(last.status, StatusCode::TOO_MANY_REQUESTS, "{}", last.raw);
	assert_eq!(last.body["error"], "too_many_attempts");
	assert!(last.headers.contains_key(header::RETRY_AFTER));
}

// FR-040 to FR-045: TOTP enrollment returns the secret once and the backup codes once
#[tokio::test]
async fn a_totp_enrollment_returns_the_secret_then_the_backup_codes_once() {
	let api = Api::new();
	let (_, client) = logged(&api, "req-1", true).await;
	let begun = api
		.send(
			api.post(&client, &path("req-1", "enrollment/totp"), &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(begun.status, StatusCode::OK, "{}", begun.raw);
	assert!(begun.body["secret"].is_string());
	// US-021: the modules of the code, for `identity-web` to draw.
	assert!(begun.body["qr"]["side"].as_u64().unwrap() > 20);
	assert!(
		begun.body["qr"]["path"]
			.as_str()
			.unwrap()
			.starts_with("M4 4h1v1h-1z")
	);
	assert!(
		begun.body["provisioning_uri"]
			.as_str()
			.unwrap()
			.starts_with("otpauth://")
	);
	assert_eq!(begun.headers[header::CACHE_CONTROL], "no-store");
	let done = api
		.send(
			api.post(
				&client,
				&path("req-1", "enrollment"),
				&json!({"factor": "totp", "code": ENROLL_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.raw);
	assert_eq!(done.body["action"], "return_to_authorization");
	assert_eq!(done.body["backup_codes"].as_array().unwrap().len(), 10);
	assert!(done.cookie("__Host-idp_session_0").is_some());
	assert!(
		done.cookie("__Host-idp_login")
			.unwrap()
			.contains("Max-Age=0")
	);
	let again = api
		.send(
			api.post(
				&client,
				&path("req-1", "enrollment"),
				&json!({"factor": "totp", "code": ENROLL_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(again.status, StatusCode::UNAUTHORIZED);
	assert!(again.body.get("backup_codes").is_none());
	// a second TOTP enrollment of the same account
	let (_, second) = logged(&api, "req-2", true).await;
	let _ = second;
}

#[tokio::test]
async fn an_enrollment_conflict_maps_to_409() {
	let api = Api::new();
	let (_, client) = logged(&api, "req-1", true).await;
	let early = api
		.send(
			api.post(
				&client,
				&path("req-1", "enrollment"),
				&json!({"factor": "totp", "code": ENROLL_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(
		(early.status, early.body["error"].as_str()),
		(StatusCode::CONFLICT, Some("enrollment_not_started"))
	);
	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let twice = api
		.send(
			api.post(&client, &path("req-1", "enrollment/totp"), &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(
		(twice.status, twice.body["error"].as_str()),
		(StatusCode::CONFLICT, Some("already_enrolled"))
	);
}

// FR-092, NFR-005, NFR-007: a `pwd` session asked for `mfa` gets a pending
// cookie, then the second factor rotates the slot cookie without a new session
#[tokio::test]
async fn a_step_up_sets_the_pending_cookie_then_rotates_the_slot_cookie() {
	let api = Api::new();
	let client = api.session().await;
	api.h.request("req-1", "");
	let signed = api.login(&client, "req-1", ANA, ANA_PASSWORD).await;
	assert_eq!(signed.status, StatusCode::OK, "{}", signed.raw);
	let old_pair = pair(&signed, "__Host-idp_session_0");
	let client = client.with(&old_pair);

	api.h.identity.set_factors(ANA, &[FactorKind::Totp]);
	api.h
		.request_with("req-2", |r| r.acr_values = vec![Acr::Mfa]);
	let resolved = api
		.send(
			api.post(&client, &path("req-2", "resolve"), &json!({})),
			Some(PEER),
		)
		.await;
	assert_eq!(resolved.status, StatusCode::OK, "{}", resolved.raw);
	assert_eq!(resolved.body, json!({"action": "second_factor"}));
	let pending = resolved.cookie("__Host-idp_login").expect("pending cookie");
	for part in [
		"HttpOnly",
		"Secure",
		"SameSite=Strict",
		"Path=/",
		"Max-Age=600",
	] {
		assert!(pending.contains(part), "{pending}");
	}
	let handle = pending.split(['=', ';']).nth(1).unwrap();
	assert!(!resolved.raw.contains(handle), "never in the body");
	assert!(resolved.cookie("__Host-idp_session_0").is_none());

	let client = client.with(&pair(&resolved, "__Host-idp_login"));
	let done = api
		.send(
			api.post(
				&client,
				&path("req-2", "second-factor"),
				&json!({"factor": "totp", "code": TOTP_CODE}),
			),
			Some(PEER),
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.raw);
	assert_eq!(
		done.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-2"})
	);
	let rotated = done.cookie("__Host-idp_session_0").expect("rotated cookie");
	for part in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
		assert!(rotated.contains(part), "{rotated}");
	}
	let new_pair = pair(&done, "__Host-idp_session_0");
	assert_ne!(new_pair, old_pair, "the cookie value rotated");
	assert!(!done.raw.contains(new_pair.split('=').nth(1).unwrap()));
	assert!(
		done.cookie("__Host-idp_login")
			.unwrap()
			.contains("Max-Age=0")
	);
	assert!(
		done.cookie("__Host-idp_session_1").is_none(),
		"no new session"
	);

	// the old value opens nothing any more; the new one gives SSO with mfa
	let browser = client.cookies.split("; ").next().unwrap().to_owned();
	let csrf = client.cookies.split("; ").nth(1).unwrap().to_owned();
	let with_cookie = |slot: &str, id: &str| {
		api.post(
			&Client {
				cookies: format!("{browser}; {csrf}; {slot}"),
				token: client.token.clone(),
			},
			&path(id, "resolve"),
			&json!({}),
		)
	};
	api.h
		.request_with("req-3", |r| r.acr_values = vec![Acr::Mfa]);
	let stale = api.send(with_cookie(&old_pair, "req-3"), Some(PEER)).await;
	assert_eq!(stale.body["action"], "login", "{}", stale.raw);
	api.h
		.request_with("req-4", |r| r.acr_values = vec![Acr::Mfa]);
	let fresh = api.send(with_cookie(&new_pair, "req-4"), Some(PEER)).await;
	assert_eq!(
		fresh.body,
		json!({"action": "return_to_authorization", "location": "/authorize/resume/req-4"})
	);
}

// Decision 17: a browser that lost its browser cookie keeps its presented
// slot: the new login goes to the next one
#[tokio::test]
async fn a_login_without_the_browser_cookie_does_not_overwrite_a_presented_slot() {
	let api = Api::new();
	let first = api.session().await;
	api.h.request("req-1", "");
	let ana = api.login(&first, "req-1", ANA, ANA_PASSWORD).await;
	let ana_pair = pair(&ana, "__Host-idp_session_0");

	// a browser id the server does not know, the same session cookie
	let lost = api.session().await.with(&ana_pair);
	api.h.request("req-2", "");
	let luis = api.login(&lost, "req-2", LUIS, LUIS_PASSWORD).await;
	assert_eq!(luis.status, StatusCode::OK, "{}", luis.raw);
	assert!(luis.cookie("__Host-idp_session_1").is_some(), "next slot");
	assert!(
		luis.cookie("__Host-idp_session_0").is_none(),
		"the presented slot is not overwritten"
	);
}
