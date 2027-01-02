//! The HTTP adapter over the use cases, with the other contexts faked: the
//! screen (US-003 to US-006, US-011) and both APIs (US-008, US-009).

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::client_registry::domain::ScopeCatalog;
use identity_provider::consent_and_grants::infrastructure::OsEntropy;
use identity_provider::consent_and_grants::interface::http::{
	CSRF_COOKIE, ConsentHttpState, DESCRIBED_CLAIMS, DESCRIBED_SCOPES, OperationLog, build_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

const ORIGIN: &str = "https://idp.yimall.co";
const FORM: &str = "application/x-www-form-urlencoded";

#[derive(Default)]
struct Log(Mutex<Vec<(String, String)>>);

impl OperationLog for Log {
	fn error_page(&self, correlation_id: &str, reason: &str) {
		let entry = (correlation_id.to_owned(), reason.to_owned());
		self.0.lock().unwrap().push(entry);
	}
}

struct Site {
	w: World,
	router: Router,
	log: Arc<Log>,
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	text: String,
}

impl Reply {
	fn header(&self, name: impl header::AsHeaderName) -> &str {
		self.headers
			.get(name)
			.map_or("", |value| value.to_str().unwrap())
	}

	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("{}", self.text))
	}

	fn has(&self, text: &str) -> bool {
		self.text.contains(text)
	}

	fn hidden(&self, name: &str) -> &str {
		let tag = format!("name=\"{name}\" value=\"");
		let start = self.text.find(&tag).expect("the field") + tag.len();
		let value = &self.text[start..];
		&value[..value.find('"').unwrap()]
	}

	fn token(&self) -> &str {
		self.hidden("csrf_token")
	}
}

fn site() -> Site {
	let w = World::new(Storage::memory());
	let log = Arc::new(Log::default());
	let screen = ConsentScreen::new(ConsentScreenPorts {
		pending: w.pending.clone(),
		sessions: w.sessions.clone(),
		clients: w.clients.clone(),
		grants: w.storage.grants.clone(),
		records: w.storage.records.clone(),
		uow: w.storage.uow.clone(),
		clock: w.clock.clone(),
	});
	let user = UserGrants::new(UserGrantsPorts {
		access: w.access.clone(),
		clients: w.clients.clone(),
		grants: w.storage.grants.clone(),
		uow: w.storage.uow.clone(),
		clock: w.clock.clone(),
	});
	let admin = AdminGrants::new(AdminGrantsPorts {
		access: w.access.clone(),
		clients: w.clients.clone(),
		grants: w.storage.grants.clone(),
		audit: w.storage.audit.clone(),
		uow: w.storage.uow.clone(),
		clock: w.clock.clone(),
	});
	let state = ConsentHttpState::new(screen, user, admin, Arc::new(OsEntropy), ORIGIN);
	Site {
		router: build_router(state.with_log(log.clone())),
		log,
		w,
	}
}

impl Site {
	async fn send(&self, method: Method, uri: &str, headers: &[(&str, &str)], body: &str) -> Reply {
		let mut builder = Request::builder().method(method).uri(uri);
		for (name, value) in headers {
			builder = builder.header(*name, *value);
		}
		let mut request = builder.body(Body::from(body.to_owned())).unwrap();
		let peer: std::net::SocketAddr = "203.0.113.5:4000".parse().unwrap();
		request.extensions_mut().insert(ConnectInfo(peer));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let (parts, body) = response.into_parts();
		let bytes = body.collect().await.unwrap().to_bytes();
		Reply {
			status: parts.status,
			headers: parts.headers,
			text: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn screen(&self, name: &str) -> Reply {
		self.send(Method::GET, &path(name), &[], "").await
	}

	async fn post(&self, name: &str, decision: &str) -> Reply {
		let screen = self.screen(name).await;
		let token = screen.token();
		self.send(
			Method::POST,
			&path(name),
			&[
				("origin", ORIGIN),
				("content-type", FORM),
				("cookie", &format!("{CSRF_COOKIE}={token}")),
				("user-agent", "Firefox"),
			],
			&format!(
				"csrf_token={token}&shown_to={}&decision={decision}",
				screen.hidden("shown_to")
			),
		)
		.await
	}

	async fn api(&self, method: Method, uri: &str, authorization: &str) -> Reply {
		self.send(method, uri, &[("authorization", authorization)], "")
			.await
	}
}

fn path(name: &str) -> String {
	format!("/consent/requests/{}", request_id(name))
}

// FR-013, FR-014, FR-016, FR-017, NFR-005 to NFR-008
#[tokio::test]
async fn the_screen_shows_the_application_and_everything_it_asks() {
	let s = site();
	s.w.clients.change(APP, |c| {
		c.client_uri = Some("https://app.example/".into());
		c.policy_uri = Some("https://app.example/privacidad".into());
		c.tos_uri = Some("https://app.example/condiciones".into());
	});
	let asked = permissions("openid profile offline_access", "birthdate raro");
	s.w.request("one", ANA, APP, asked, true);
	let page = s.screen("one").await;
	assert_eq!(page.status, StatusCode::OK);
	for expected in [
		"<html lang=\"es\">",
		"<h1><bdi>App app-a</bdi> quiere acceder a tu cuenta</h1>",
		"<li>identificación con tu cuenta de Yimall</li>",
		"<li>acceso cuando no estás presente</li>",
		"<li>acceso a tu fecha de nacimiento</li>",
		"<li>permiso «<bdi>raro</bdi>», sin descripción disponible</li>",
		"src=\"https://app.example/logo.png\" alt=\"\"",
		"href=\"https://app.example/\"",
		"href=\"https://app.example/privacidad\"",
		"href=\"https://app.example/condiciones\"",
		"value=\"accept\">Permitir</button>",
		"class=\"secondary\">Cancelar</button>",
	] {
		assert!(page.has(expected), "{expected}: {}", page.text);
	}
	assert_eq!(page.text.matches("<button").count(), 2);
	assert_eq!(page.text.matches("<h1").count(), 1);
	assert_eq!(page.text.matches("<form").count(), 1);
	for forbidden in ["<script", " style=", "<style", "onclick"] {
		assert!(!page.has(forbidden), "{forbidden}");
	}
	assert_eq!(
		page.header(header::CONTENT_SECURITY_POLICY),
		"default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'; \
		 img-src https://app.example; frame-ancestors 'none'"
	);
	assert_eq!(page.header(header::CACHE_CONTROL), "no-store");
	let cookie = page.header(header::SET_COOKIE);
	assert!(cookie.starts_with(&format!("{CSRF_COOKIE}={};", page.token())));
	assert!(cookie.ends_with("Path=/; HttpOnly; Secure; SameSite=Lax"));
	// FR-008-like: looking changes nothing.
	assert!(s.w.audit().await.is_empty());
	assert_eq!(s.w.result("one").await, ConsentStatus::Undecided);
	let style = s.send(Method::GET, "/consent/style.css", &[], "").await;
	assert_eq!(
		style.header(header::CONTENT_TYPE),
		"text/css; charset=utf-8"
	);
}

// What the client registered is hostile until proven otherwise
#[tokio::test]
async fn the_metadata_of_the_client_cannot_inject_anything() {
	let s = site();
	s.w.clients.change(APP, |c| {
		c.name = Some("<script>alert(1)</script>\"'&".into());
		c.logo_uri = Some("http://app.example/logo.png".into());
		c.client_uri = Some("javascript:alert(1)".into());
		c.policy_uri = Some("data:text/html,x".into());
		c.tos_uri = Some("https://app.example/\"><img src=x>".into());
	});
	s.w.request("one", ANA, APP, permissions("openid", "<b>x</b>"), false);
	let page = s.screen("one").await;
	assert!(page.has("&lt;script&gt;alert(1)&lt;/script&gt;&quot;&#39;&amp;"));
	assert!(page.has("&lt;b&gt;x&lt;/b&gt;"));
	for forbidden in ["<script", "javascript:", "data:", "<img", "<b>"] {
		assert!(!page.has(forbidden), "{forbidden}: {}", page.text);
	}
	assert!(
		!page
			.header(header::CONTENT_SECURITY_POLICY)
			.contains("img-src")
	);
	// Without a name, its identifier; without links, no section.
	s.w.clients.change(APP, |c| {
		c.name = Some("  ".into());
		c.tos_uri = None;
	});
	let page = s.screen("one").await;
	assert!(page.has("<bdi>app-a</bdi>"));
	assert!(!page.has("Sobre la aplicación"));
}

// SPEC, section 16
#[test]
fn every_scope_of_the_catalog_and_every_standard_claim_is_described() {
	let catalog = ScopeCatalog::default_mvp();
	for scope in catalog.scopes().iter() {
		assert!(
			DESCRIBED_SCOPES
				.iter()
				.any(|(name, _)| *name == scope.as_str()),
			"{}",
			scope.as_str()
		);
	}
	// OpenID Connect Core 1.0, section 5.1.
	for claim in "sub name given_name family_name middle_name nickname preferred_username \
	              profile picture website email email_verified gender birthdate zoneinfo locale \
	              phone_number phone_number_verified address updated_at"
		.split_whitespace()
	{
		assert!(
			DESCRIBED_CLAIMS.iter().any(|(name, _)| *name == claim),
			"{claim}"
		);
	}
}

// FR-019, FR-020, FR-023, decision C-04
#[tokio::test]
async fn a_decision_sends_the_browser_back() {
	let s = site();
	s.w.request("yes", ANA, APP, permissions("openid", ""), false);
	s.w.request("no", ANA, "app-b", permissions("openid", ""), false);
	for (name, decision, expected) in [
		(
			"yes",
			"accept",
			ConsentStatus::Accepted(permissions("openid", "")),
		),
		("no", "reject", ConsentStatus::Rejected),
	] {
		let reply = s.post(name, decision).await;
		assert_eq!(reply.status, StatusCode::OK);
		let refresh = format!("content=\"0; url=/back/{}\"", request_id(name));
		assert!(reply.has(&refresh), "{}", reply.text);
		assert!(reply.has(&format!("<a href=\"/back/{}\">", request_id(name))));
		assert_eq!(s.w.result(name).await, expected);
		// Arriving again by navigation: straight back.
		let again = s.screen(name).await;
		assert_eq!(again.status, StatusCode::SEE_OTHER);
		assert_eq!(
			again.header(header::LOCATION),
			format!("/back/{}", request_id(name))
		);
	}
	let audit = s.w.audit().await;
	assert_eq!(audit[0].data().context, context());
}

// NFR-007
#[tokio::test]
async fn a_forged_form_decides_nothing() {
	let s = site();
	s.w.request("one", ANA, APP, permissions("openid", ""), false);
	let page = s.screen("one").await;
	let token = page.token().to_owned();
	let other = s.screen("one").await.token().to_owned();
	assert_ne!(token, other);
	let cookie = format!("{CSRF_COOKIE}={token}");
	let shown_to = page.hidden("shown_to");
	let good = format!("csrf_token={token}&shown_to={shown_to}&decision=accept");
	let site_header = ("sec-fetch-site", "cross-site");
	for (headers, body, status, reason) in [
		(vec![("cookie", &*cookie)], good.clone(), 403, "csrf"),
		(
			vec![("cookie", &*cookie), ("origin", "https://evil.example")],
			good.clone(),
			403,
			"csrf",
		),
		(
			vec![("cookie", &*cookie), ("origin", "null"), site_header],
			good.clone(),
			403,
			"csrf",
		),
		(vec![("origin", ORIGIN)], good.clone(), 403, "csrf"),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("csrf_token={other}&decision=accept"),
			403,
			"csrf",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			"decision=accept".to_owned(),
			403,
			"csrf",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("csrf_token={token}"),
			400,
			"malformed_form",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("csrf_token={token}&decision=maybe"),
			400,
			"malformed_form",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("{good}&decision=reject"),
			400,
			"malformed_form",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("csrf_token={token}&decision=accept"),
			400,
			"other_user",
		),
		(
			vec![("cookie", &*cookie), ("origin", ORIGIN)],
			format!("{good}&x={}", "x".repeat(5_000)),
			400,
			"malformed_form",
		),
	] {
		let mut headers = headers;
		headers.push(("content-type", FORM));
		let reply = s.send(Method::POST, &path("one"), &headers, &body).await;
		assert_eq!(reply.status.as_u16(), status, "{body}");
		assert_eq!(s.log.0.lock().unwrap().last().unwrap().1, reason);
	}
	let json = s
		.send(
			Method::POST,
			&path("one"),
			&[
				("cookie", &cookie),
				("origin", ORIGIN),
				("content-type", "text/plain"),
			],
			&good,
		)
		.await;
	assert_eq!(json.status, StatusCode::BAD_REQUEST);
	assert_eq!(s.w.result("one").await, ConsentStatus::Undecided);
	// The browser keeps its token among tabs, and the good form passes.
	let kept = s
		.send(Method::GET, &path("one"), &[("cookie", &cookie)], "")
		.await;
	assert_eq!(kept.token(), token);
	assert!(kept.headers.get(header::SET_COOKIE).is_none());
	let headers = [
		("cookie", &*cookie),
		("origin", "null"),
		("sec-fetch-site", "same-origin"),
		("content-type", FORM),
	];
	let accepted = s.send(Method::POST, &path("one"), &headers, &good).await;
	assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
	assert!(s.w.grant(ANA, APP).await.is_some());
}

// FR-011, FR-012, FR-022, FR-045, NFR-010
#[tokio::test]
async fn the_error_page_tells_nothing_but_its_correlation_identifier() {
	let s = site();
	s.w.request("other", LUIS, APP, permissions("openid", ""), false);
	s.w.request("client", ANA, "app-b", permissions("openid", ""), false);
	s.w.clients.change("app-b", |c| c.active = false);
	for (uri, reason) in [
		(path("unknown"), "unusable_request"),
		("/consent/requests/%FF".to_owned(), "unusable_request"),
		("/consent/requests/x".to_owned(), "unusable_request"),
		(path("other"), "no_session_of_the_user"),
		(path("client"), "client_not_active"),
	] {
		let page = s.send(Method::GET, &uri, &[], "").await;
		assert_eq!(page.status, StatusCode::BAD_REQUEST, "{uri}");
		assert!(page.has("La solicitud no se pudo completar"));
		assert!(page.headers.get(header::LOCATION).is_none());
		assert!(page.headers.get(header::SET_COOKIE).is_none());
		assert_eq!(page.header(header::CACHE_CONTROL), "no-store");
		let (correlation, logged) = s.log.0.lock().unwrap().last().unwrap().clone();
		assert_eq!(logged, reason);
		assert_eq!(correlation.len(), 32);
		assert!(page.has(&format!("<code>{correlation}</code>")));
		assert!(!page.has(reason) && !page.has("app-b"), "{}", page.text);
	}
	*s.w.pending.down.lock().unwrap() = true;
	let page = s.screen("other").await;
	assert_eq!(page.status, StatusCode::SERVICE_UNAVAILABLE);
	let log = format!("{:?}", s.log.0.lock().unwrap());
	assert!(!log.contains(&request_id("other")));
}

// NFR-010: neither the audit nor what is published keeps a credential
#[tokio::test]
async fn no_identifier_nor_token_is_left_behind() {
	let s = site();
	s.w.request("one", ANA, APP, permissions("openid", ""), false);
	let csrf = s.screen("one").await.token().to_owned();
	assert_eq!(s.post("one", "accept").await.status, StatusCode::OK);
	let ana = format!("user:{ANA}");
	s.api(Method::DELETE, "/consent/grants/app-a", &ana).await;
	let audit = "/admin/consent/audit-events";
	let audit = s.api(Method::GET, audit, "admin").await;
	assert!(audit.has("consent_accepted") || audit.has("grant_created"));
	let published = s.w.storage.outbox.pending().await.unwrap();
	let left = format!("{} {published:?} {:?}", audit.text, s.w.audit().await);
	let id = RequestId::parse(&request_id("one")).unwrap();
	for secret in [id.expose(), id.hash().as_str(), &csrf, &ana, CSRF_COOKIE] {
		assert!(!left.contains(secret));
	}
}

// FR-026, FR-028, FR-029, FR-027
#[tokio::test]
async fn the_api_of_the_user() {
	let s = site();
	s.w.granted(ANA, APP, permissions("openid profile", "email"))
		.await;
	s.w.granted(LUIS, "app-b", permissions("openid", "")).await;
	let ana = format!("user:{ANA}");
	let found = s.api(Method::GET, "/consent/grants?x=1", &ana).await;
	assert_eq!(found.status, StatusCode::OK);
	assert_eq!(
		found.json(),
		json!({
			"grants": [{
				"client_id": APP,
				"client_name": "App app-a",
				"logo_uri": "https://app.example/logo.png",
				"scopes": ["openid", "profile"],
				"claims": ["email"],
				"first_granted_at": T0,
				"last_extended_at": T0,
			}],
			"page": 1,
			"page_size": 100,
			"has_more": false,
		})
	);
	assert_eq!(found.header(header::CACHE_CONTROL), "no-store");
	for (method, uri, status, error) in [
		(
			Method::GET,
			"/consent/grants?page=0",
			400,
			"invalid_request",
		),
		(
			Method::GET,
			"/consent/grants?page=1&page=1",
			400,
			"invalid_request",
		),
		(Method::DELETE, "/consent/grants/app-b", 404, "not_found"),
		(Method::DELETE, "/consent/grants/%FF", 404, "not_found"),
	] {
		let reply = s.api(method, uri, &ana).await;
		assert_eq!(reply.status.as_u16(), status, "{uri}");
		assert_eq!(reply.json()["error"], error);
	}
	let gone = s.api(Method::DELETE, "/consent/grants/app-a", &ana).await;
	assert_eq!((gone.status, &*gone.text), (StatusCode::NO_CONTENT, ""));
	assert_eq!(s.w.grant(ANA, APP).await, None);
	for headers in [
		vec![],
		vec![("authorization", "user:nobody")],
		vec![("authorization", &*ana), ("authorization", &*ana)],
	] {
		let reply = s.send(Method::GET, "/consent/grants", &headers, "").await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
		assert_eq!(reply.json()["error"], "unauthenticated");
		assert_eq!(reply.header(header::WWW_AUTHENTICATE), "Bearer");
	}
	*s.w.access.refuse.lock().unwrap() = Some(AccessError::Unavailable);
	let reply = s.api(Method::GET, "/consent/grants", &ana).await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(reply.json()["error"], "temporarily_unavailable");
}

// FR-031 to FR-034, FR-048, FR-050
#[tokio::test]
async fn the_api_of_the_administrator() {
	let s = site();
	s.w.granted(ANA, APP, permissions("openid", "email")).await;
	let by_client = "/admin/consent/grants?client_id=app-a";
	let found = s.api(Method::GET, by_client, "admin").await;
	assert_eq!(found.status, StatusCode::OK, "{}", found.text);
	assert_eq!(found.json()["grants"][0]["sub"], ANA);
	let one = format!("/admin/consent/grants/{ANA}/app-a");
	for (method, uri, status, error) in [
		(Method::GET, "/admin/consent/grants", 400, "invalid_request"),
		(
			Method::GET,
			"/admin/consent/grants?sub=x",
			400,
			"invalid_request",
		),
		(
			Method::GET,
			"/admin/consent/audit-events?type=x",
			400,
			"invalid_request",
		),
		(
			Method::DELETE,
			"/admin/consent/grants/x/app-a",
			404,
			"not_found",
		),
	] {
		let reply = s.api(method, uri, "admin").await;
		assert_eq!(reply.status.as_u16(), status, "{uri}");
		assert_eq!(reply.json()["error"], error);
	}
	for (refusal, status, error, challenge) in [
		(
			AccessError::Unauthenticated,
			401,
			"unauthenticated",
			"Bearer",
		),
		(
			AccessError::MfaRequired,
			401,
			"insufficient_user_authentication",
			"Bearer error=\"insufficient_user_authentication\", acr_values=\"mfa\"",
		),
		(AccessError::Forbidden, 403, "forbidden", ""),
	] {
		*s.w.access.refuse.lock().unwrap() = Some(refusal);
		for (method, uri) in [
			(Method::GET, by_client),
			(Method::DELETE, &*one),
			(Method::GET, "/admin/consent/audit-events"),
		] {
			let reply = s.api(method, uri, "admin").await;
			assert_eq!(reply.status.as_u16(), status, "{uri}");
			assert_eq!(reply.json()["error"], error);
			assert_eq!(reply.header(header::WWW_AUTHENTICATE), challenge);
		}
		*s.w.access.refuse.lock().unwrap() = None;
	}
	let gone = s.api(Method::DELETE, &one, "admin").await;
	assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
	let audit = "/admin/consent/audit-events?type=grant_revoked";
	let audit = s.api(Method::GET, audit, "admin").await.json();
	assert_eq!(audit["page_size"], 100);
	assert_eq!(
		audit["events"],
		json!([{
			"type": "grant_revoked",
			"sub": ANA,
			"client_id": APP,
			"scopes": ["openid"],
			"claims": ["email"],
			"cause": "administrator",
			"actor": {"type": "administrator", "id": ADMIN},
			"ip": "203.0.113.5",
			"user_agent": null,
			"occurred_at": T0,
			"occurred_at_iso": "2027-01-15T08:00:00Z",
		}])
	);
}

/// What `HEAD` and the other methods must not do.
#[tokio::test]
async fn only_the_documented_methods_act() {
	let s = site();
	s.w.granted(ANA, APP, permissions("openid", "")).await;
	s.w.request("one", ANA, APP, permissions("openid email", ""), false);
	let ana = format!("user:{ANA}");
	for (method, uri) in [
		(Method::HEAD, path("one")),
		(Method::PUT, path("one")),
		(Method::GET, "/consent/grants/app-a".to_owned()),
		(Method::POST, "/consent/grants/app-a".to_owned()),
	] {
		s.api(method, &uri, &ana).await;
	}
	assert!(s.w.grant(ANA, APP).await.is_some());
	assert_eq!(s.w.result("one").await, ConsentStatus::Undecided);
}

// US-014: the same consent in JSON, for `identity-web`.

impl Site {
	async fn interaction(&self, name: &str) -> Reply {
		self.send(Method::GET, &interaction(name), &[], "").await
	}

	async fn answer(&self, name: &str, csrf: &str, body: Value) -> Reply {
		self.send(
			Method::POST,
			&interaction(name),
			&[
				("origin", ORIGIN),
				("content-type", "application/json"),
				("cookie", &format!("{CSRF_COOKIE}={csrf}")),
				("x-csrf-token", csrf),
			],
			&body.to_string(),
		)
		.await
	}
}

fn interaction(name: &str) -> String {
	format!("/consent/interactions/{}", request_id(name))
}

// FR-058
#[tokio::test]
async fn the_api_gives_what_is_left_to_accept() {
	let s = site();
	s.w.clients.change(APP, |c| {
		c.client_uri = Some("https://app.example/".into());
		c.policy_uri = Some("javascript:alert(1)".into());
	});
	s.w.request("one", ANA, APP, permissions("openid profile", ""), true);
	let reply = s.interaction("one").await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
	let view = reply.json();
	assert_eq!(view["action"], "consent");
	assert_eq!(view["client"]["name"], "App app-a");
	assert_eq!(view["client"]["logo_uri"], "https://app.example/logo.png");
	assert_eq!(view["client"]["client_uri"], "https://app.example/");
	assert!(view["client"]["policy_uri"].is_null(), "not a link");
	assert_eq!(
		view["permissions"],
		json!([
			"identificación con tu cuenta de Yimall",
			"acceso a tu perfil: nombre, nombre de usuario y fecha de nacimiento",
		])
	);
	let cookie = reply.header(header::SET_COOKIE);
	assert!(cookie.starts_with(&format!(
		"{CSRF_COOKIE}={};",
		view["csrf_token"].as_str().unwrap()
	)));
	assert!(s.w.audit().await.is_empty(), "looking changes nothing");
}

// FR-059
#[tokio::test]
async fn the_api_records_the_decision_and_says_where_to_go() {
	for (decision, status) in [("accept", true), ("reject", false)] {
		let s = site();
		s.w.request("one", ANA, APP, permissions("openid", ""), true);
		let view = s.interaction("one").await.json();
		let csrf = view["csrf_token"].as_str().unwrap();
		let body = json!({"decision": decision, "shown_to": view["shown_to"]});
		let reply = s.answer("one", csrf, body.clone()).await;
		assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
		assert_eq!(reply.json()["action"], "return_to_authorization");
		let location = reply.json()["location"].clone();
		assert_eq!(location, format!("/back/{}", request_id("one")));
		let result = s.w.result("one").await;
		assert_ne!(result, ConsentStatus::Undecided);
		assert_eq!(result == ConsentStatus::Rejected, !status);
		// Already decided: reading it or answering again only goes back.
		assert_eq!(s.interaction("one").await.json()["location"], location);
		s.answer("one", csrf, body).await;
		assert_eq!(s.w.result("one").await, result);
	}
}

// FR-060, NFR-007
#[tokio::test]
async fn the_api_refuses_without_telling_the_cause() {
	let s = site();
	s.w.request("one", ANA, APP, permissions("openid", ""), true);
	let view = s.interaction("one").await.json();
	let csrf = view["csrf_token"].as_str().unwrap();
	let other = s
		.answer(
			"one",
			csrf,
			json!({"decision": "accept", "shown_to": "another"}),
		)
		.await;
	let unknown = s.interaction("nothing").await;
	for reply in [&other, &unknown] {
		assert_eq!(reply.status, StatusCode::NOT_FOUND);
		let mut body = reply.json();
		let id = body["correlation_id"].take();
		assert_eq!(id.as_str().unwrap().len(), 32);
		assert_eq!(body["error"], "not_found");
		assert_eq!(body["error_description"], "la solicitud no está disponible");
	}
	let reasons: Vec<String> = s
		.log
		.0
		.lock()
		.unwrap()
		.iter()
		.map(|(_, why)| why.clone())
		.collect();
	assert_eq!(reasons, ["other_user", "unusable_request"]);

	let accept = json!({"decision": "accept", "shown_to": view["shown_to"]});
	let path = interaction("one");
	let cookie = format!("{CSRF_COOKIE}={csrf}");
	for (origin, token) in [(ORIGIN, ""), ("https://evil.example", csrf)] {
		let headers = [
			("origin", origin),
			("content-type", "application/json"),
			("cookie", cookie.as_str()),
			("x-csrf-token", token),
		];
		let reply = s
			.send(Method::POST, &path, &headers, &accept.to_string())
			.await;
		assert_eq!(reply.status, StatusCode::FORBIDDEN);
		assert_eq!(reply.json()["error"], "csrf_invalid");
	}
	for bad in [json!({}), json!({"decision": "maybe", "shown_to": "x"})] {
		let reply = s.answer("one", csrf, bad).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST);
	}
	assert_eq!(s.w.result("one").await, ConsentStatus::Undecided);
}
