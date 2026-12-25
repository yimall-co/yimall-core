//! `POST /token` over the router: format, client authentication (US-008),
//! limit of failures (US-019) and IP block (FR-142, FR-143).

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::middleware::from_fn_with_state;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::ports::{BlockStatus, IpBlockQuery};
use identity_provider::audit_and_security::domain::ClientIp;
use identity_provider::audit_and_security::interface::http::reject_blocked_ip;
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::*;
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::authorization::infrastructure::{CachingClientKeys, RustCryptoClientJose};
use identity_provider::authorization::interface::http::{TokenHttpState, build_token_router};
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::key_management::application::ports::{JoseCrypto, KeyGenerator};
use identity_provider::key_management::domain::{Algorithm, PrivateKeyDer};
use identity_provider::key_management::infrastructure::crypto::{
	RustCryptoJose, RustCryptoKeyGenerator,
};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

const T0: i64 = 1_800_000_000;
const ISSUER: &str = "https://idp.yimall.co";
const ENDPOINT: &str = "https://idp.yimall.co/token";
const IP: &str = "203.0.113.10";
const OTHER_IP: &str = "198.51.100.7";
const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";
/// Needs URL encoding inside `Authorization: Basic`.
const SECRET: &str = "s3cr:t +%&";

struct Signer {
	key: PrivateKeyDer,
	jwk: Value,
}

impl Signer {
	async fn new() -> Self {
		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::Es256)
			.await
			.unwrap();
		let mut jwk = pair.public_jwk.to_json();
		jwk["kid"] = "k1".into();
		Self {
			key: pair.private_key,
			jwk,
		}
	}

	fn jws(&self, claims: &Value) -> String {
		let b64 = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
		let header = json!({"alg": "ES256", "kid": "k1"}).to_string();
		let input = format!(
			"{}.{}",
			b64(header.as_bytes()),
			b64(claims.to_string().as_bytes())
		);
		let signature = RustCryptoJose
			.sign(Algorithm::Es256, &self.key, input.as_bytes())
			.unwrap();
		format!("{input}.{}", b64(&signature))
	}
}

#[derive(Default)]
struct Directory {
	clients: Mutex<Vec<RegisteredClient>>,
	secret_checks: Mutex<Vec<(String, String)>>,
	down: AtomicBool,
}

#[async_trait]
impl ClientDirectory for Directory {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("down"));
		}
		Ok(self
			.clients
			.lock()
			.unwrap()
			.iter()
			.find(|client| client.client_id.as_str() == client_id)
			.cloned())
	}

	async fn verify_secret(&self, client_id: &str, secret: &str) -> Result<bool, DomainError> {
		self.secret_checks
			.lock()
			.unwrap()
			.push((client_id.to_owned(), secret.to_owned()));
		Ok(secret == SECRET)
	}
}

struct NoFetch;

#[async_trait]
impl JwksFetcher for NoFetch {
	async fn fetch(&self, _: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		Err(DomainError::unavailable("no network"))
	}
}

#[derive(Default)]
struct Grant {
	calls: Mutex<Vec<(String, Vec<String>)>>,
	refuse: Mutex<Option<GrantError>>,
}

#[async_trait]
impl GrantHandler for Grant {
	async fn handle(&self, request: GrantRequest<'_>) -> Result<TokenResponse, GrantError> {
		self.calls.lock().unwrap().push((
			request.client.client_id.as_str().to_owned(),
			request
				.form
				.all("resource")
				.into_iter()
				.map(str::to_owned)
				.collect(),
		));
		if let Some(error) = self.refuse.lock().unwrap().clone() {
			return Err(error);
		}
		Ok(TokenResponse {
			access_token: "AT".to_owned(),
			expires_in: 900,
			scope: "openid".to_owned(),
			id_token: None,
			refresh_token: Some("RT".to_owned()),
		})
	}
}

#[derive(Default)]
struct Blocks(Mutex<Option<Result<BlockStatus, DomainError>>>);

#[async_trait]
impl IpBlockQuery for Blocks {
	async fn is_blocked(&self, _: &ClientIp) -> Result<BlockStatus, DomainError> {
		self.0
			.lock()
			.unwrap()
			.clone()
			.unwrap_or(Ok(BlockStatus::NotBlocked))
	}
}

fn client(id: &str, method: AuthMethod, signer: &Signer) -> RegisteredClient {
	RegisteredClient {
		client_id: ClientId::parse(id).unwrap(),
		state: ClientState::Active,
		trust: ClientTrust::FirstParty,
		open_registration: false,
		tokens_invalid_before: None,
		redirect_uris: Vec::new(),
		post_logout_redirect_uris: Vec::new(),
		grant_types: vec!["authorization_code".to_owned()],
		scopes: ScopeSet::parse("openid profile").unwrap(),
		auth_method: method,
		assertion_alg: (method == AuthMethod::PrivateKeyJwt).then_some(SigningAlg::Es256),
		keys: ClientKeys::Inline(json!({"keys": [signer.jwk]})),
		id_token_alg: SigningAlg::Rs256,
		id_token_encryption: None,
		userinfo_alg: None,
		userinfo_encryption: None,
		request_object_alg: None,
	}
}

struct App {
	router: Router,
	store: InMemoryStore,
	clock: Arc<ManualClock>,
	directory: Arc<Directory>,
	grant: Arc<Grant>,
	blocks: Arc<Blocks>,
	signer: Signer,
	stranger: Signer,
}

struct Answer {
	status: StatusCode,
	headers: HeaderMap,
	body: Value,
}

impl Answer {
	fn header(&self, name: header::HeaderName) -> &str {
		self.headers
			.get(name)
			.map_or("", |value| value.to_str().unwrap())
	}

	#[track_caller]
	fn assert_error(&self, status: u16, error: &str) {
		assert_eq!(
			(self.status.as_u16(), self.body["error"].as_str()),
			(status, Some(error)),
			"{}",
			self.body
		);
	}
}

#[derive(Default)]
struct Call {
	basic: Option<(String, String)>,
	authorization: Vec<String>,
	form: Vec<(&'static str, String)>,
	ip: Option<String>,
}

fn encode(value: &str) -> String {
	form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

impl Call {
	fn new() -> Self {
		Self::default().with("grant_type", "authorization_code")
	}

	fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
		self.form.push((name, value.into()));
		self
	}

	fn basic(mut self, id: &str, secret: &str) -> Self {
		self.basic = Some((id.to_owned(), secret.to_owned()));
		self
	}

	fn post(self, id: &str, secret: &str) -> Self {
		self.with("client_id", id).with("client_secret", secret)
	}

	fn assertion(self, assertion: String) -> Self {
		self.with("client_assertion_type", ASSERTION_TYPE)
			.with("client_assertion", assertion)
	}
}

impl App {
	async fn new() -> Self {
		let signer = Signer::new().await;
		let stranger = Signer::new().await;
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let directory = Arc::new(Directory::default());
		directory.clients.lock().unwrap().extend([
			client("app-web", AuthMethod::SecretBasic, &signer),
			client("app-post", AuthMethod::SecretPost, &signer),
			client("app-movil", AuthMethod::None, &signer),
			client("svc-jwt", AuthMethod::PrivateKeyJwt, &signer),
		]);
		let grant = Arc::new(Grant::default());
		let blocks = Arc::new(Blocks::default());
		let shared_clock: Arc<dyn Clock> = clock.clone();
		let crypto = ClientCrypto::new(
			Arc::new(RustCryptoClientJose::new(Arc::new(
				identity_provider::authorization::infrastructure::OsEntropy,
			))),
			Arc::new(CachingClientKeys::new(
				Arc::new(NoFetch),
				shared_clock.clone(),
			)),
		);
		let authenticator = Arc::new(ClientAuthenticator::new(ClientAuthenticatorPorts {
			clients: directory.clone(),
			crypto,
			uow: Arc::new(store.clone()),
			clock: shared_clock.clone(),
			issuer: ISSUER.to_owned(),
			token_endpoint: ENDPOINT.to_owned(),
		}));
		let endpoint = Arc::new(TokenEndpoint::new(TokenEndpointPorts {
			authenticator,
			attempts: Arc::new(store.clone()),
			uow: Arc::new(store.clone()),
			clock: shared_clock,
			grants: GrantHandlers::new().with(GrantType::AuthorizationCode, grant.clone()),
		}));
		let query: Arc<dyn IpBlockQuery> = blocks.clone();
		let router = build_token_router(TokenHttpState::new(endpoint), |route| {
			route.layer(from_fn_with_state(query, reject_blocked_ip))
		});
		Self {
			router,
			store,
			clock,
			directory,
			grant,
			blocks,
			signer,
			stranger,
		}
	}

	fn change(&self, id: &str, change: impl FnOnce(&mut RegisteredClient)) {
		let mut clients = self.directory.clients.lock().unwrap();
		change(
			clients
				.iter_mut()
				.find(|c| c.client_id.as_str() == id)
				.unwrap(),
		);
	}

	async fn raw(
		&self,
		method: Method,
		content_type: &str,
		authorization: &[String],
		body: String,
		ip: &str,
	) -> Answer {
		let mut request = Request::builder()
			.method(method)
			.uri("/token")
			.header(header::CONTENT_TYPE, content_type);
		for value in authorization {
			request = request.header(header::AUTHORIZATION, value);
		}
		let address = SocketAddr::new(ip.parse::<IpAddr>().unwrap(), 4000);
		let request = request
			.extension(ConnectInfo(address))
			.body(Body::from(body))
			.unwrap();
		let response = self.router.clone().oneshot(request).await.unwrap();
		let status = response.status();
		let headers = response.headers().clone();
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
		Answer {
			status,
			headers,
			body,
		}
	}

	async fn send(&self, call: Call) -> Answer {
		let mut authorization = call.authorization;
		if let Some((id, secret)) = call.basic {
			let pair = format!("{}:{}", encode(&id), encode(&secret));
			authorization.push(format!("Basic {}", STANDARD.encode(pair)));
		}
		let body = form_urlencoded::Serializer::new(String::new())
			.extend_pairs(&call.form)
			.finish();
		self.raw(
			Method::POST,
			"application/x-www-form-urlencoded",
			&authorization,
			body,
			call.ip.as_deref().unwrap_or(IP),
		)
		.await
	}

	fn claims(&self, jti: &str) -> Value {
		json!({"iss": "svc-jwt", "sub": "svc-jwt", "aud": ENDPOINT,
			"exp": T0 + 60, "jti": jti})
	}

	async fn jwt(&self, claims: &Value) -> Answer {
		self.send(Call::new().assertion(self.signer.jws(claims)))
			.await
	}

	fn event_types(&self) -> Vec<String> {
		self.store
			.audit_events()
			.iter()
			.map(AuditEvent::event_type)
			.collect()
	}

	async fn published(&self) -> Vec<(String, Value)> {
		self.store
			.outbox()
			.pending()
			.await
			.unwrap()
			.into_iter()
			.map(|row| (row.message.event_type, row.message.payload))
			.collect()
	}

	async fn fail(&self, times: usize) {
		for _ in 0..times {
			self.send(Call::new().basic("app-web", "wrong"))
				.await
				.assert_error(401, "invalid_client");
		}
	}

	async fn ok(&self) -> Answer {
		self.send(Call::new().basic("app-web", SECRET)).await
	}
}

// FR-047: success and error carry the no-cache and security headers
#[tokio::test]
async fn every_answer_is_json_without_cache() {
	let app = App::new().await;
	let ok = app.ok().await;
	assert_eq!(ok.status, StatusCode::OK);
	assert_eq!(
		ok.body,
		json!({"access_token": "AT", "token_type": "Bearer", "expires_in": 900,
			"scope": "openid", "refresh_token": "RT"})
	);
	app.blocks
		.0
		.lock()
		.unwrap()
		.replace(Ok(BlockStatus::Blocked {
			retry_after_secs: 77,
		}));
	let blocked = app.ok().await;
	app.blocks.0.lock().unwrap().take();
	let get = app
		.raw(Method::GET, "text/plain", &[], String::new(), IP)
		.await;
	let denied = app.send(Call::new().basic("app-web", "no")).await;
	for answer in [&ok, &blocked, &get, &denied] {
		assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
		assert_eq!(answer.header(header::PRAGMA), "no-cache");
		assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
		assert_eq!(answer.header(header::REFERRER_POLICY), "no-referrer");
		assert!(answer.body.is_object(), "{}", answer.status);
	}
}

// FR-046
#[tokio::test]
async fn only_a_urlencoded_post_without_repetitions_is_processed() {
	let app = App::new().await;
	let form = "application/x-www-form-urlencoded";
	let good = "grant_type=authorization_code&client_id=app-movil";
	for method in [Method::GET, Method::PUT, Method::DELETE] {
		app.raw(method, form, &[], good.to_owned(), IP)
			.await
			.assert_error(400, "invalid_request");
	}
	app.raw(Method::POST, "application/json", &[], "{}".to_owned(), IP)
		.await
		.assert_error(400, "invalid_request");
	for body in [
		format!("{good}&grant_type=authorization_code"),
		format!("{good}&client_id=app-movil"),
		format!("{good}&x=1&x=2"),
		format!("{good}&code=%00"),
		format!("{good}&code=%ff"),
		format!("{good}&code={}", "a".repeat(70_000)),
	] {
		app.raw(Method::POST, form, &[], body, IP)
			.await
			.assert_error(400, "invalid_request");
	}
	assert!(app.grant.calls.lock().unwrap().is_empty());
	// `resource` may repeat (RFC 8707) and reaches the grant.
	let call = Call::new()
		.with("client_id", "app-movil")
		.with("resource", "https://a.example")
		.with("resource", "https://b.example");
	assert_eq!(app.send(call).await.status, StatusCode::OK);
	assert_eq!(
		app.grant.calls.lock().unwrap()[0].1,
		["https://a.example", "https://b.example"]
	);
}

// FR-048, FR-049: the secret is URL-decoded inside Basic
#[tokio::test]
async fn secrets_are_verified_by_the_registered_method() {
	let app = App::new().await;
	assert_eq!(app.ok().await.status, StatusCode::OK);
	assert_eq!(
		app.send(Call::new().post("app-post", SECRET)).await.status,
		StatusCode::OK
	);
	assert_eq!(
		*app.directory.secret_checks.lock().unwrap(),
		[
			("app-web".to_owned(), SECRET.to_owned()),
			("app-post".to_owned(), SECRET.to_owned())
		]
	);
	let wrong = app.send(Call::new().basic("app-web", "no")).await;
	wrong.assert_error(401, "invalid_client");
	assert_eq!(
		wrong.header(header::WWW_AUTHENTICATE),
		"Basic realm=\"identity-provider\""
	);
	let wrong = app.send(Call::new().post("app-post", "no")).await;
	wrong.assert_error(400, "invalid_client");
	assert_eq!(wrong.header(header::WWW_AUTHENTICATE), "");
	// The same `client_id` in the body is not a second method.
	assert_eq!(
		app.send(
			Call::new()
				.basic("app-web", SECRET)
				.with("client_id", "app-web")
		)
		.await
		.status,
		StatusCode::OK
	);
}

// FR-051, FR-052: other method, two methods, unreadable header
#[tokio::test]
async fn any_other_presentation_is_invalid_client() {
	let app = App::new().await;
	let assertion = app.signer.jws(&app.claims("x"));
	let in_body = [
		Call::new().post("app-web", SECRET),
		Call::new().with("client_id", "app-web"),
		Call::new().with("client_id", "app-post"),
		Call::new().post("app-movil", SECRET),
		Call::new(),
		Call::new()
			.post("app-web", SECRET)
			.assertion(assertion.clone()),
		Call::new().post("app-fantasma", SECRET),
		Call::new().post("svc-jwt", SECRET),
	];
	for call in in_body {
		let answer = app.send(call).await;
		answer.assert_error(400, "invalid_client");
		assert_eq!(answer.header(header::WWW_AUTHENTICATE), "");
	}
	let basic = |value: &str| format!("Basic {}", STANDARD.encode(value));
	let with_header = [
		Call::new()
			.basic("app-web", SECRET)
			.with("client_secret", SECRET),
		Call::new()
			.basic("app-web", SECRET)
			.with("client_id", "app-post"),
		Call::new().basic("app-web", SECRET).assertion(assertion),
		Call::new().basic("app-post", SECRET),
		Call::new().basic("app-movil", ""),
		Call {
			authorization: vec!["Bearer abc".to_owned()],
			..Call::new().with("client_id", "app-movil")
		},
		Call {
			authorization: vec!["Basic ###".to_owned()],
			..Call::new()
		},
		Call {
			authorization: vec![basic("app-web")],
			..Call::new()
		},
		Call {
			authorization: vec![basic("app-web:%zz")],
			..Call::new()
		},
		Call {
			authorization: vec![basic("app-web:a"), basic("app-web:b")],
			..Call::new()
		},
	];
	for call in with_header {
		let answer = app.send(call).await;
		answer.assert_error(401, "invalid_client");
		assert!(answer.header(header::WWW_AUTHENTICATE).starts_with("Basic"));
	}
	assert!(app.grant.calls.lock().unwrap().is_empty());
}

// FR-052, BR-012, BR-013: the state is read at each request
#[tokio::test]
async fn a_suspended_or_revoked_client_is_refused() {
	let app = App::new().await;
	for state in [ClientState::Suspended, ClientState::Revoked] {
		app.change("app-web", |c| c.state = state);
		app.ok().await.assert_error(401, "invalid_client");
		app.change("app-movil", |c| c.state = state);
		app.send(Call::new().with("client_id", "app-movil"))
			.await
			.assert_error(400, "invalid_client");
	}
	assert!(app.directory.secret_checks.lock().unwrap().is_empty());
}

// FR-050
#[tokio::test]
async fn a_valid_client_assertion_authenticates_once() {
	let app = App::new().await;
	assert_eq!(app.jwt(&app.claims("j1")).await.status, StatusCode::OK);
	app.jwt(&app.claims("j1"))
		.await
		.assert_error(400, "invalid_client");
	let mut claims = app.claims("j2");
	claims["aud"] = json!(["https://other.example", ISSUER]);
	claims["exp"] = json!(T0 + MAX_ASSERTION_SECS);
	let call = Call::new()
		.with("client_id", "svc-jwt")
		.assertion(app.signer.jws(&claims));
	assert_eq!(app.send(call).await.status, StatusCode::OK);
	// Once it expires the `jti` is free again, the old assertion is not.
	app.clock.advance_secs(61);
	let mut claims = app.claims("j1");
	claims["exp"] = json!(T0 + 120);
	assert_eq!(app.jwt(&claims).await.status, StatusCode::OK);
}

// FR-050, FR-052
#[tokio::test]
async fn an_invalid_client_assertion_is_invalid_client() {
	let app = App::new().await;
	let defects = [
		("iss", json!("otra-app")),
		("sub", json!("otra-app")),
		("aud", json!("https://otro.example.com")),
		("aud", json!([])),
		("exp", json!(T0)),
		("exp", Value::Null),
		("exp", json!(T0 + MAX_ASSERTION_SECS + 1)),
		("nbf", json!(T0 + 120)),
		("iat", json!(T0 + 120)),
		("jti", Value::Null),
		("jti", json!("")),
		("jti", json!("x".repeat(257))),
	];
	for (index, (claim, value)) in defects.into_iter().enumerate() {
		let mut claims = app.claims(&format!("d{index}"));
		claims[claim] = value;
		// One pair per case, so the limit of failures does not answer first.
		let call = Call {
			ip: Some(format!("192.0.2.{index}")),
			..Call::new().assertion(app.signer.jws(&claims))
		};
		app.send(call).await.assert_error(400, "invalid_client");
	}
	let good = app.claims("k");
	let stranger = app.stranger.jws(&good);
	let none = format!(
		"{}.{}.",
		URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
		URL_SAFE_NO_PAD.encode(good.to_string())
	);
	for assertion in [stranger, none, "not-a-jwt".to_owned()] {
		app.send(
			Call::new()
				.with("client_id", "svc-jwt")
				.assertion(assertion),
		)
		.await
		.assert_error(400, "invalid_client");
	}
	// Wrong or missing type, type alone, `client_id` of another.
	let signed = app.signer.jws(&good);
	for call in [
		Call::new()
			.with("client_assertion_type", "jwt")
			.with("client_assertion", signed.clone()),
		Call::new().with("client_assertion", signed.clone()),
		Call::new()
			.with("client_id", "svc-jwt")
			.with("client_assertion_type", ASSERTION_TYPE),
		Call::new()
			.with("client_id", "app-web")
			.assertion(signed.clone()),
	] {
		app.send(call).await.assert_error(400, "invalid_client");
	}
	// Registered for another algorithm, or without reachable keys.
	app.change("svc-jwt", |c| c.assertion_alg = Some(SigningAlg::Rs256));
	app.jwt(&app.claims("alg"))
		.await
		.assert_error(400, "invalid_client");
	app.change("svc-jwt", |c| {
		c.assertion_alg = None;
		c.keys = ClientKeys::Uri("https://svc.example/jwks.json".to_owned());
	});
	app.jwt(&app.claims("uri"))
		.await
		.assert_error(400, "invalid_client");
	assert!(app.grant.calls.lock().unwrap().is_empty());
}

// FR-053, FR-054
#[tokio::test]
async fn the_grant_type_is_checked_after_the_client() {
	let app = App::new().await;
	let call = |grant: &str| {
		Call::default()
			.with("grant_type", grant)
			.basic("app-web", SECRET)
	};
	for grant in [
		"password",
		"implicit",
		"urn:ietf:params:oauth:grant-type:device_code",
	] {
		app.send(call(grant))
			.await
			.assert_error(400, "unsupported_grant_type");
	}
	app.send(Call::default().basic("app-web", SECRET))
		.await
		.assert_error(400, "invalid_request");
	app.send(call("refresh_token"))
		.await
		.assert_error(400, "unauthorized_client");
	// Registered, but no handler serves it.
	app.change("app-web", |c| {
		c.grant_types.push("client_credentials".to_owned())
	});
	app.send(call("client_credentials"))
		.await
		.assert_error(400, "unsupported_grant_type");
	assert!(app.grant.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn refusals_of_the_grant_are_answered_as_they_are() {
	let app = App::new().await;
	for error in [
		ProtocolError::InvalidGrant,
		ProtocolError::InvalidScope,
		ProtocolError::InvalidTarget,
		ProtocolError::InvalidRequest,
	] {
		*app.grant.refuse.lock().unwrap() = Some(GrantError::Refused(error));
		app.ok().await.assert_error(400, &error.to_string());
	}
	*app.grant.refuse.lock().unwrap() =
		Some(GrantError::Unavailable(DomainError::unavailable("x")));
	app.ok().await.assert_error(503, "temporarily_unavailable");
}

// FR-120
#[tokio::test]
async fn a_dependency_down_is_503_and_not_counted() {
	let app = App::new().await;
	app.directory.down.store(true, Ordering::SeqCst);
	for _ in 0..12 {
		app.ok().await.assert_error(503, "temporarily_unavailable");
	}
	app.directory.down.store(false, Ordering::SeqCst);
	assert_eq!(app.ok().await.status, StatusCode::OK);
	assert!(app.store.audit_events().is_empty());
}

// FR-117, FR-138: audit and outbox with the client and the IP
#[tokio::test]
async fn a_client_authentication_failure_is_audited_and_published() {
	let app = App::new().await;
	app.send(Call::new().basic("app-web", "wrong-secret"))
		.await
		.assert_error(401, "invalid_client");
	assert_eq!(app.event_types(), ["client_authentication_failed"]);
	let published = app.published().await;
	assert_eq!(published.len(), 1);
	assert_eq!(published[0].0, "client_authentication_failed");
	assert_eq!(published[0].1, json!({"client_id": "app-web", "ip": IP}));
	assert!(!format!("{:?}", app.store.audit_events()).contains("wrong-secret"));
	// A `client_id` that could not be stored is left out.
	app.send(Call::new().post("a\u{e9} b", "s"))
		.await
		.assert_error(400, "invalid_client");
	assert_eq!(app.published().await[1].1, json!({"ip": IP}));
}

#[tokio::test]
async fn a_failure_that_cannot_be_recorded_is_503() {
	let app = App::new().await;
	app.store.fail_next_commit();
	app.send(Call::new().basic("app-web", "no"))
		.await
		.assert_error(503, "temporarily_unavailable");
	assert!(app.store.audit_events().is_empty());
	assert!(app.published().await.is_empty());
}

// FR-109, BR-018: ten failures block the pair for 300 seconds
#[tokio::test]
async fn ten_failures_block_the_pair() {
	let app = App::new().await;
	app.fail(4).await;
	*app.grant.refuse.lock().unwrap() = Some(GrantError::Refused(ProtocolError::InvalidGrant));
	for _ in 0..5 {
		app.ok().await.assert_error(400, "invalid_grant");
	}
	// Nine do not block.
	app.ok().await.assert_error(400, "invalid_grant");
	app.grant.refuse.lock().unwrap().take();
	let processed = app.grant.calls.lock().unwrap().len();

	app.clock.advance_secs(30);
	let blocked = app.ok().await;
	assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(blocked.header(header::RETRY_AFTER), "300");
	assert!(blocked.body["error"].is_string());
	assert_eq!(app.grant.calls.lock().unwrap().len(), processed);
	assert_eq!(app.event_types().last().unwrap(), "token_rate_limited");
	assert_eq!(
		app.published().await.last().unwrap().1,
		json!({"client_id": "app-web", "ip": IP})
	);
	// Only the pair.
	let other = Call {
		ip: Some(OTHER_IP.to_owned()),
		..Call::new().basic("app-web", SECRET)
	};
	assert_eq!(app.send(other).await.status, StatusCode::OK);
	assert_eq!(
		app.send(Call::new().with("client_id", "app-movil"))
			.await
			.status,
		StatusCode::OK
	);
	app.clock.advance_secs(269);
	assert_eq!(app.ok().await.status, StatusCode::TOO_MANY_REQUESTS);
	app.clock.advance_secs(1);
	assert_eq!(app.ok().await.status, StatusCode::OK);
}

#[tokio::test]
async fn nine_failures_do_not_block() {
	let app = App::new().await;
	app.fail(9).await;
	assert_eq!(app.ok().await.status, StatusCode::OK);
}

#[tokio::test]
async fn old_failures_and_other_errors_do_not_count() {
	let app = App::new().await;
	app.fail(5).await;
	app.clock.advance_secs(360);
	app.fail(5).await;
	app.clock.advance_secs(30);
	assert_eq!(app.ok().await.status, StatusCode::OK);
	for _ in 0..10 {
		app.send(Call::default().basic("app-web", SECRET))
			.await
			.assert_error(400, "invalid_request");
	}
	assert_eq!(app.ok().await.status, StatusCode::OK);
}

// FR-142, FR-143: the block of audit-and-security, fail open
#[tokio::test]
async fn a_blocked_ip_is_not_processed_and_a_failed_query_is_ignored() {
	let app = App::new().await;
	app.blocks
		.0
		.lock()
		.unwrap()
		.replace(Ok(BlockStatus::Blocked {
			retry_after_secs: 77,
		}));
	let blocked = app.ok().await;
	assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(blocked.header(header::RETRY_AFTER), "77");
	assert!(app.directory.secret_checks.lock().unwrap().is_empty());
	assert!(app.store.audit_events().is_empty());
	app.blocks
		.0
		.lock()
		.unwrap()
		.replace(Err(DomainError::unavailable("down")));
	assert_eq!(app.ok().await.status, StatusCode::OK);
}
