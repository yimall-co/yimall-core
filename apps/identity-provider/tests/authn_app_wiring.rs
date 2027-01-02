//! Wiring of `authentication` in the composition root (T-07b): the full router
//! mounts `/authn` without clashing with the other contexts, the identity ACL
//! adapters are the real ones, the outbox reaches the central copy, the session
//! maintenance runs (FR-053), the sign-in endpoints refuse a blocked IP
//! (FR-107) and the configuration fails closed. In memory only.

#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use harness::{Harness, OTHER_PASSWORD, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::app::{
	Adapters, AuditSecurity, Authentication, IdentityAccounts, KeyManagement,
	KeyManagementAdapters, behind_trusted_proxies, build_app_with_authentication,
};
use identity_provider::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, ClientIp, DetectionType, IpBlock, IpBlockId, OriginContext,
	TrustedProxies,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::authentication::application::ports::{
	EmailContent, PendingRequest, PendingRequestId, PromptSet,
};
use identity_provider::authentication::domain::{CloseCause, SecretText};
use identity_provider::authentication::infrastructure::memory::ManualClock;
use identity_provider::authentication::infrastructure::{
	AuthnConfig, DEFAULT_MAINTENANCE_INTERVAL, DevEmailSender, HIBP_URL_VAR,
	MAINTENANCE_INTERVAL_VAR,
};
use identity_provider::authentication::interface::http::AUDIT_EVENTS_PATH;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::identity_and_accounts::domain::{AccountState, AdminRole};
use identity_provider::key_management::infrastructure::config::KeyManagementConfig;
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "token-de-administracion-0123456789";
const ISSUER: &str = "https://idp.yimall.co";
const IP: &str = "203.0.113.9";
const EMAIL: &str = "ana@yimall.co";

/// Every sign-in endpoint of the end user (FR-107, BR-035).
const SIGN_IN_ENDPOINTS: &[(&str, &str)] = &[
	("POST", "login"),
	("GET", "second-factor"),
	("POST", "second-factor"),
	("POST", "second-factor/email-code"),
	("POST", "enrollment"),
	("POST", "enrollment/totp"),
	("POST", "enrollment/email-code"),
	("POST", "recovery"),
	("POST", "recovery/code"),
	("GET", "recovery/second-factor"),
	("POST", "recovery/second-factor"),
	("POST", "recovery/second-factor/email-code"),
	("POST", "recovery/password"),
];

fn now() -> Timestamp {
	Timestamp::from_epoch_secs(
		SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap()
			.as_secs() as i64,
	)
}

fn app_config(admin_token: Option<&str>) -> AppConfig {
	AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "unused.pem".into(),
		tls_key_path: "unused.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: admin_token.map(str::to_owned),
		max_body_bytes: 64 * 1024,
		database_url: None,
		context_databases: Default::default(),
	}
}

fn audit_of(config: &AppConfig) -> AuditSecurity {
	AuditSecurity::in_memory(
		config,
		&AuditConfig::from_lookup(|_| None).expect("configuration"),
		ISSUER,
	)
}

struct Full {
	router: Router,
	audit: AuditSecurity,
	identity: IdentityAccounts,
	authentication: Authentication,
	accounts: Harness,
	mail: DevEmailSender,
	clock: Arc<ManualClock>,
}

async fn full_with(admin_token: Option<&str>) -> Full {
	let config = app_config(admin_token);
	let audit = audit_of(&config);
	let mut identity = IdentityAccounts::in_memory(&config, &audit, |_| None).expect("identity");
	// Same storage, fast hasher: the accounts are seeded through it.
	let accounts = Harness::from_adapters(
		identity.adapters.clone(),
		identity.adapters.unit_of_work.clone(),
	);
	identity.adapters = accounts.adapters.clone();
	let mut authentication =
		Authentication::in_memory(&config, &audit, &identity, ISSUER, |_| None)
			.expect("authentication");
	let mail = DevEmailSender::new();
	let clock = Arc::new(ManualClock::new(now()));
	authentication.adapters = authentication
		.adapters
		.clone()
		.with_email_sender(Arc::new(mail.clone()))
		.with_clock(clock.clone());
	let key_config = KeyManagementConfig::from_lookup(|_| None);
	let km = KeyManagement::start(KeyManagementAdapters::in_memory(&key_config))
		.await
		.unwrap();
	audit.connect_key_management(&km);
	let router = build_app_with_authentication(
		&config,
		Adapters::in_memory(&config),
		&km,
		ISSUER,
		&audit,
		&identity,
		&authentication,
	);
	Full {
		router,
		audit,
		identity,
		authentication,
		accounts,
		mail,
		clock,
	}
}

async fn full() -> Full {
	full_with(Some(TOKEN)).await
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	text: String,
}

impl Reply {
	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or(Value::Null)
	}

	fn cookie(&self, prefix: &str) -> Option<String> {
		self.headers
			.get_all(header::SET_COOKIE)
			.iter()
			.filter_map(|value| value.to_str().ok())
			.find(|line| line.starts_with(prefix))
			.map(|line| line.split(';').next().unwrap().to_owned())
	}

	fn assert_common_headers(&self, context: &str) {
		for (name, expected) in [
			(header::CACHE_CONTROL, "no-store"),
			(header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
			(header::REFERRER_POLICY, "no-referrer"),
			(header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
			(
				header::STRICT_TRANSPORT_SECURITY,
				"max-age=31536000; includeSubDomains",
			),
		] {
			assert_eq!(
				self.headers.get(name).and_then(|v| v.to_str().ok()),
				Some(expected),
				"{context}"
			);
		}
	}
}

/// A browser: its cookies and CSRF token.
struct Browser {
	cookies: Vec<String>,
	token: String,
}

impl Browser {
	fn keep(&mut self, cookie: String) {
		let name = cookie.split('=').next().unwrap().to_owned();
		self.cookies
			.retain(|held| !held.starts_with(&format!("{name}=")));
		self.cookies.push(cookie);
	}
}

impl Full {
	async fn send(&self, method: Method, uri: &str, headers: &[(&str, &str)], body: &str) -> Reply {
		let mut builder = Request::builder().method(method).uri(uri);
		for (name, value) in headers {
			builder = builder.header(*name, *value);
		}
		let mut request = builder.body(Body::from(body.to_owned())).unwrap();
		request.extensions_mut().insert(ConnectInfo(
			format!("{IP}:5000").parse::<SocketAddr>().unwrap(),
		));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let (parts, body) = response.into_parts();
		let bytes = body.collect().await.unwrap().to_bytes();
		Reply {
			status: parts.status,
			headers: parts.headers,
			text: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn get(&self, uri: &str, token: Option<&str>) -> Reply {
		let bearer = token.map(|token| format!("Bearer {token}"));
		let headers: Vec<(&str, &str)> = bearer
			.iter()
			.map(|value| ("authorization", value.as_str()))
			.collect();
		self.send(Method::GET, uri, &headers, "").await
	}

	async fn browser(&self) -> Browser {
		let reply = self.get("/authn/csrf", None).await;
		assert_eq!(reply.status, StatusCode::OK);
		Browser {
			cookies: vec![
				reply.cookie("__Host-idp_browser").unwrap(),
				reply.cookie("__Host-idp_csrf").unwrap(),
			],
			token: reply.json()["csrf_token"].as_str().unwrap().to_owned(),
		}
	}

	/// A state-changing request of the browser; it keeps the cookies received.
	async fn post(&self, browser: &mut Browser, uri: &str, body: Value) -> Reply {
		let cookies = browser.cookies.join("; ");
		let reply = self
			.send(
				Method::POST,
				uri,
				&[
					("origin", ISSUER),
					("cookie", &cookies),
					("x-csrf-token", &browser.token),
					("content-type", "application/json"),
				],
				&body.to_string(),
			)
			.await;
		let received: Vec<String> = reply
			.headers
			.get_all(header::SET_COOKIE)
			.iter()
			.filter_map(|value| value.to_str().ok())
			.map(|line| line.split(';').next().unwrap().to_owned())
			.collect();
		for cookie in received {
			browser.keep(cookie);
		}
		reply
	}

	fn pending(&self, id: &str) -> PendingRequestId {
		let id = PendingRequestId::parse(id).unwrap();
		self.authentication
			.authorization
			.add_request(PendingRequest {
				id: id.clone(),
				prompt: PromptSet::default(),
				max_age: None,
				acr_values: Vec::new(),
				login_hint: None,
				id_token_hint_sub: None,
				client_id: Some("app-web".to_owned()),
			});
		id
	}

	async fn seed_account(&self) {
		self.accounts
			.seed_credentials(EMAIL, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
	}

	async fn login(&self, browser: &mut Browser, request: &str, password: &str) -> Reply {
		self.pending(request);
		self.post(
			browser,
			&format!("/authn/requests/{request}/login"),
			json!({"identifier": EMAIL, "password": password}),
		)
		.await
	}

	/// The last one-time code sent by `authentication`.
	fn code(&self) -> SecretText {
		self.mail
			.sent()
			.into_iter()
			.rev()
			.find_map(|message| match message.content {
				EmailContent::OneTimeCode { code, .. } => Some(code),
				EmailContent::SecurityNotice(_) => None,
			})
			.expect("a code was sent")
	}

	async fn block_the_ip(&self) {
		let at = now();
		let ip = ClientIp::parse(IP).unwrap();
		let alert = Alert::raise_threshold(
			AlertId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
			DetectionType::IpManyAccounts,
			AlertSubject::Ip(ip),
			55,
			21,
			at,
		)
		.unwrap();
		let block = IpBlock::start(
			IpBlockId::parse("00000000-0000-4000-8000-00000000b001").unwrap(),
			ip,
			alert.id().clone(),
			at,
		);
		let mut tx = self.audit.adapters.unit_of_work.begin().await.unwrap();
		tx.alerts().insert(&alert).await.unwrap();
		tx.ip_blocks().save(&block).await.unwrap();
		tx.commit().await.unwrap();
	}
}

// The full router is built without route clashes (axum panics on them), every
// context still answers and `/authn` carries the common headers (FR-109)
#[tokio::test(flavor = "multi_thread")]
async fn the_full_app_mounts_authentication_next_to_the_other_contexts() {
	let app = full().await;
	let csrf = app.get("/authn/csrf", None).await;
	assert_eq!(csrf.status, StatusCode::OK);
	csrf.assert_common_headers("csrf");
	let unknown = app.get("/authn/unknown", None).await;
	assert_eq!(unknown.status, StatusCode::NOT_FOUND);
	unknown.assert_common_headers("unknown");
	let wrong_method = app.get("/authn/requests/r1/login", None).await;
	assert_eq!(wrong_method.status, StatusCode::METHOD_NOT_ALLOWED);
	wrong_method.assert_common_headers("405");
	for path in [
		"/admin/accounts/audit-events",
		"/admin/audit-events",
		"/admin/security-audit-events",
		"/jwks.json",
	] {
		let reply = app.get(path, Some(TOKEN)).await;
		assert_eq!(reply.status, StatusCode::OK, "{path}");
	}
	assert_eq!(AUDIT_EVENTS_PATH, "/admin/authn/audit-events");
	assert_eq!(
		app.get(AUDIT_EVENTS_PATH, None).await.status,
		StatusCode::UNAUTHORIZED
	);
	let reply = app.get(AUDIT_EVENTS_PATH, Some(TOKEN)).await;
	assert_eq!(reply.status, StatusCode::OK);
	reply.assert_common_headers("admin");
}

// Without `IDP_ADMIN_TOKEN` the administrator route denies everything
#[tokio::test(flavor = "multi_thread")]
async fn an_unconfigured_administrator_is_denied() {
	let app = full_with(None).await;
	for token in [None, Some(""), Some(TOKEN)] {
		assert_eq!(
			app.get(AUDIT_EVENTS_PATH, token).await.status,
			StatusCode::UNAUTHORIZED
		);
	}
}

// FR-107 on the HTML screens: the real «is this IP blocked?» guard answers
// them with the block screen, without processing the request
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_sees_the_block_screen_on_the_html_sign_in_routes() {
	let app = full().await;
	app.block_the_ip().await;
	for path in [
		"login",
		"second-factor",
		"second-factor/email-code",
		"enrollment",
		"enrollment/totp",
		"enrollment/email-code",
	] {
		let reply = app
			.send(
				Method::POST,
				&format!("/signin/requests/r1/{path}"),
				&[("content-type", "application/x-www-form-urlencoded")],
				"",
			)
			.await;
		assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS, "{path}");
		assert_eq!(
			reply.headers[header::CONTENT_TYPE],
			"text/html; charset=utf-8",
			"{path}"
		);
		assert!(reply.headers.contains_key(header::RETRY_AFTER), "{path}");
		assert!(reply.text.contains("Acceso bloqueado temporalmente"));
		assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	}
}

// NFR-011: only the origin of `IDP_ISSUER` may change state
#[tokio::test(flavor = "multi_thread")]
async fn another_origin_is_refused() {
	let app = full().await;
	let browser = app.browser().await;
	let cookies = browser.cookies.join("; ");
	let reply = app
		.send(
			Method::POST,
			"/authn/requests/r1/login",
			&[
				("origin", "https://evil.example"),
				("cookie", &cookies),
				("x-csrf-token", &browser.token),
				("content-type", "application/json"),
			],
			"{}",
		)
		.await;
	assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

// The login goes through the real `identity-and-accounts`; its events leave by
// the own outbox and reach the central copy of `audit-and-security` (FR-106)
#[tokio::test(flavor = "multi_thread")]
async fn a_login_uses_identity_and_feeds_the_central_copy() {
	let app = full().await;
	app.seed_account().await;
	let mut browser = app.browser().await;
	let rejected = app.login(&mut browser, "r1", OTHER_PASSWORD).await;
	assert_eq!(rejected.status, StatusCode::UNAUTHORIZED);
	let reply = app.login(&mut browser, "r2", PASSWORD).await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	assert_eq!(reply.json()["action"], "return_to_authorization");

	let trail = app.get(AUDIT_EVENTS_PATH, Some(TOKEN)).await;
	assert!(trail.text.contains("login_succeeded"), "{}", trail.text);
	assert!(!trail.text.contains(PASSWORD));

	let relay = app.authentication.outbox_relay();
	for _ in 0..10 {
		if !relay.poll_once().await.unwrap().progress() {
			break;
		}
	}
	let central = app
		.audit
		.adapters
		.queries
		.search(&Default::default(), 1)
		.await
		.unwrap();
	assert_eq!(central.events.len(), 1);
	assert_eq!(central.events[0].origin(), OriginContext::Authentication);
}

// The recovery finds the account and sets the password through the identity
// ACL; identity audits it (US-009)
#[tokio::test(flavor = "multi_thread")]
async fn the_password_recovery_is_wired_to_identity() {
	let app = full().await;
	app.seed_account().await;
	let mut browser = app.browser().await;
	app.pending("r1");
	let base = "/authn/requests/r1/recovery";
	let reply = app
		.post(&mut browser, base, json!({"identifier": EMAIL}))
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	let code = app.code();
	let reply = app
		.post(
			&mut browser,
			&format!("{base}/code"),
			json!({"identifier": EMAIL, "code": code.expose()}),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	assert_eq!(reply.json()["action"], "new_password");
	let reply = app
		.post(
			&mut browser,
			&format!("{base}/password"),
			json!({"password": OTHER_PASSWORD}),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	assert_eq!(reply.json()["action"], "return_to_authorization");
	let identity_trail = app.get("/admin/accounts/audit-events", Some(TOKEN)).await;
	assert!(
		identity_trail.text.contains("password_reset"),
		"{}",
		identity_trail.text
	);
	// The identity relay carries it to the central copy.
	let relay = app.identity.outbox_relay();
	for _ in 0..10 {
		if !relay.poll_once().await.unwrap().progress() {
			break;
		}
	}
	let central = app
		.audit
		.adapters
		.queries
		.search(&Default::default(), 1)
		.await
		.unwrap();
	assert!(
		central
			.events
			.iter()
			.any(|event| event.origin() == OriginContext::IdentityAndAccounts)
	);
	let mut other = app.browser().await;
	assert_eq!(
		app.login(&mut other, "r2", OTHER_PASSWORD).await.status,
		StatusCode::OK
	);
}

// The enrollment reaches the factors of identity (US-005)
#[tokio::test(flavor = "multi_thread")]
async fn the_second_factor_enrollment_is_wired_to_identity() {
	let app = full().await;
	app.seed_account().await;
	let mut browser = app.browser().await;
	let id = PendingRequestId::parse("r1").unwrap();
	app.authentication
		.authorization
		.add_request(PendingRequest {
			id,
			prompt: PromptSet::default(),
			max_age: None,
			acr_values: vec![identity_provider::authentication::domain::Acr::Mfa],
			login_hint: None,
			id_token_hint_sub: None,
			client_id: None,
		});
	let reply = app
		.post(
			&mut browser,
			"/authn/requests/r1/login",
			json!({"identifier": EMAIL, "password": PASSWORD}),
		)
		.await;
	assert_eq!(
		reply.json()["action"],
		"factor_enrollment",
		"{}",
		reply.text
	);
	let reply = app
		.post(
			&mut browser,
			"/authn/requests/r1/enrollment/email-code",
			json!({}),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	let code = app.code();
	let reply = app
		.post(
			&mut browser,
			"/authn/requests/r1/enrollment",
			json!({"factor": "email", "code": code.expose()}),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	assert!(reply.json()["backup_codes"].is_array(), "{}", reply.text);
}

// FR-053: the periodic maintenance closes the expired sessions and tells
// `authorization`
#[tokio::test(flavor = "multi_thread")]
async fn the_session_maintenance_runs_periodically() {
	let app = full().await;
	app.seed_account().await;
	let mut browser = app.browser().await;
	assert_eq!(
		app.login(&mut browser, "r1", PASSWORD).await.status,
		StatusCode::OK
	);
	app.clock.advance_secs(400 * 24 * 3600);
	let background = app.authentication.spawn_background();
	assert_eq!(background.task_names(), ["session-maintenance"]);
	tokio::time::timeout(Duration::from_secs(5), async {
		while app.authentication.authorization.closed_notices().is_empty() {
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the maintenance ran");
	tokio::time::timeout(Duration::from_secs(5), background.shutdown())
		.await
		.expect("the shutdown ends");
	assert_eq!(
		app.authentication.authorization.closed_notices()[0].1,
		CloseCause::Expiration
	);
}

// FR-107, BR-035: a blocked IP gets 429 on every sign-in endpoint, before the
// request is processed
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_is_refused_on_every_sign_in_endpoint() {
	let app = full().await;
	app.seed_account().await;
	app.block_the_ip().await;
	for (method, step) in SIGN_IN_ENDPOINTS {
		let uri = format!("/authn/requests/r1/{step}");
		let method: Method = method.parse().unwrap();
		// No CSRF, no body: the block is decided before anything else.
		let reply = app.send(method, &uri, &[], "").await;
		assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS, "{uri}");
		assert_eq!(reply.json()["error"], "too_many_requests", "{uri}");
		assert!(reply.headers.contains_key(header::RETRY_AFTER), "{uri}");
		reply.assert_common_headers(&uri);
	}
	let mut browser = app.browser().await;
	let reply = app.login(&mut browser, "r2", PASSWORD).await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert!(app.mail.sent().is_empty());
	let trail = app.get(AUDIT_EVENTS_PATH, Some(TOKEN)).await;
	assert!(!trail.text.contains("login_succeeded"), "{}", trail.text);
}

// FR-107 lists the sign-in endpoints only: the rest is not guarded
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_still_reaches_what_is_not_a_sign_in_endpoint() {
	let app = full().await;
	app.block_the_ip().await;
	let mut browser = app.browser().await;
	app.pending("r1");
	for (uri, body) in [
		("/authn/requests/r1/resolve", json!({})),
		("/authn/requests/r1/account", json!({"other": true})),
		("/authn/requests/r1/cancel", json!({})),
		("/authn/logout/resolve", json!({})),
	] {
		let reply = app.post(&mut browser, uri, body).await;
		assert_ne!(reply.status, StatusCode::TOO_MANY_REQUESTS, "{uri}");
	}
	assert_eq!(
		app.get(AUDIT_EVENTS_PATH, Some(TOKEN)).await.status,
		StatusCode::OK
	);
}

fn lookup(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + Copy {
	let map: &'static HashMap<String, String> = Box::leak(Box::new(
		vars.iter()
			.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
			.collect(),
	));
	move |name| map.get(name).cloned()
}

// Decision 21: without the variable (or blank) no third party is called
#[tokio::test]
async fn without_configuration_there_is_no_third_party_and_the_interval_defaults() {
	for vars in [
		&[][..],
		&[(HIBP_URL_VAR, "  "), (MAINTENANCE_INTERVAL_VAR, "")][..],
	] {
		let config = AuthnConfig::from_lookup(lookup(vars)).unwrap();
		assert!(config.leaked_password_probe.is_none());
		assert_eq!(config.maintenance_interval, DEFAULT_MAINTENANCE_INTERVAL);
	}
	let app = full().await;
	assert!(
		app.authentication
			.adapters
			.leaked_password_probe
			.is_leaked(&SecretText::new(PASSWORD))
			.await
			.is_err()
	);
}

#[test]
fn a_valid_configuration_is_read() {
	let config = AuthnConfig::from_lookup(lookup(&[
		(HIBP_URL_VAR, "https://api.pwnedpasswords.com/range/"),
		(MAINTENANCE_INTERVAL_VAR, "15"),
	]))
	.unwrap();
	assert!(config.leaked_password_probe.is_some());
	assert_eq!(config.maintenance_interval, Duration::from_secs(15));
}

// An invalid value prevents the start; the error names the variable, never its
// value (NFR-007)
#[test]
fn an_invalid_value_names_the_variable_only() {
	for (variable, value) in [
		(HIBP_URL_VAR, "http://secret-host.example/range/"),
		(HIBP_URL_VAR, "https://user:secret@host.example/range/"),
		(HIBP_URL_VAR, "secret"),
		(MAINTENANCE_INTERVAL_VAR, "0"),
		(MAINTENANCE_INTERVAL_VAR, "secret"),
	] {
		let config = app_config(None);
		let audit = audit_of(&config);
		let identity = IdentityAccounts::in_memory(&config, &audit, |_| None).unwrap();
		let vars = [(variable, value)];
		let error = Authentication::in_memory(&config, &audit, &identity, ISSUER, lookup(&vars))
			.err()
			.expect(value);
		let shown = format!("{error} {error:?}");
		assert!(shown.contains(variable), "{shown}");
		assert!(!shown.contains("secret"), "{shown}");
	}
}

#[test]
fn an_issuer_that_is_not_https_is_refused() {
	let config = app_config(None);
	let audit = audit_of(&config);
	let identity = IdentityAccounts::in_memory(&config, &audit, |_| None).unwrap();
	assert!(
		Authentication::in_memory(&config, &audit, &identity, "http://idp.yimall.co", |_| None)
			.is_err()
	);
}

// With a database that does not answer the start fails: no silent fall back to
// memory, and the password of the URL is never shown
#[tokio::test]
async fn an_unreachable_database_fails_the_start() {
	let mut config = app_config(None);
	let audit = audit_of(&config);
	let identity = IdentityAccounts::in_memory(&config, &audit, |_| None).unwrap();
	config.database_url = Some("postgres://idp:hunter2pw@127.0.0.1:1/idp".to_owned());
	let error = Authentication::from_config(&config, &audit, &identity, ISSUER, |_| None)
		.await
		.err()
		.expect("it must not start");
	assert!(!format!("{error} {error:?}").contains("hunter2pw"));
}

// FR-107: the recovery screens refuse a blocked IP like the JSON routes; the
// logout screens do not
#[tokio::test]
async fn a_blocked_ip_gets_the_block_screen_on_the_recovery_screens_only() {
	let full = full().await;
	full.pending("req-1");
	full.block_the_ip().await;
	for (method, tail) in [
		(Method::GET, "recovery"),
		(Method::POST, "recovery"),
		(Method::POST, "recovery/code"),
		(Method::POST, "recovery/second-factor"),
		(Method::POST, "recovery/second-factor/email-code"),
		(Method::POST, "recovery/password"),
	] {
		let uri = format!("/signin/requests/req-1/{tail}");
		let reply = full.send(method.clone(), &uri, &[], "").await;
		assert_eq!(
			reply.status,
			StatusCode::TOO_MANY_REQUESTS,
			"{method} {uri}"
		);
		assert!(
			reply.text.contains("Acceso bloqueado temporalmente"),
			"{uri}"
		);
	}
	let logout = full.send(Method::GET, "/signin/logout", &[], "").await;
	assert_eq!(logout.status, StatusCode::OK, "{}", logout.text);
}

// US-024 (FR-088, FR-090): behind the proxy of ADR-006 a block stops only its
// own address, and a request without one is never charged to the proxy
#[tokio::test(flavor = "multi_thread")]
async fn behind_the_proxy_a_block_stops_only_the_blocked_address() {
	let mut app = full().await;
	app.block_the_ip().await;
	app.router = behind_trusted_proxies(
		app.router.clone(),
		TrustedProxies::parse("10.0.0.2").unwrap(),
	);
	let call = async |path: &str, forwarded: Option<&str>| {
		let mut builder = Request::builder()
			.method(Method::POST)
			.uri(path)
			.header("content-type", "application/json");
		if let Some(ip) = forwarded {
			builder = builder.header("x-forwarded-for", ip);
		}
		let mut request = builder.body(Body::from("{}")).unwrap();
		request
			.extensions_mut()
			.insert(ConnectInfo("10.0.0.2:5000".parse::<SocketAddr>().unwrap()));
		app.router.clone().oneshot(request).await.unwrap().status()
	};
	let login = "/authn/requests/r1/login";
	assert_eq!(call(login, Some(IP)).await, StatusCode::TOO_MANY_REQUESTS);
	// It passes the block and reaches the CSRF check.
	assert_eq!(
		call(login, Some("198.51.100.4")).await,
		StatusCode::FORBIDDEN
	);
	// The limits by address fail closed without one.
	for path in ["/accounts/register", "/register"] {
		assert_eq!(
			call(path, None).await,
			StatusCode::SERVICE_UNAVAILABLE,
			"{path}"
		);
	}
}
