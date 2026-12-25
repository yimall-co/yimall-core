//! `GET` and `POST /authorize` over the router (US-001 to US-005).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http_body_util::BodyExt;
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::{
	ClientCrypto, ClientRedirect, IdTokenHints, RequestObjects, StartAuthorization,
	StartAuthorizationPorts,
};
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::authorization::infrastructure::{
	CachingClientKeys, OsEntropy, RustCryptoClientJose, SignInScreens,
};
use identity_provider::authorization::interface::http::{
	AuthorizeHttpState, OperationLog, build_router,
};
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::key_management::application::ports::{JoseCrypto, KeyGenerator};
use identity_provider::key_management::domain::{Algorithm, PrivateKeyDer};
use identity_provider::key_management::infrastructure::crypto::{
	RustCryptoJose, RustCryptoKeyGenerator,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

const T0: i64 = 1_800_000_000;
const ISSUER: &str = "https://idp.yimall.co";
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const CB: &str = "https://app.yimall.co/callback";
const API: &str = "https://api.yimall.co";
const BILLING: &str = "https://billing.yimall.co";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const COOKIE: &str = "__Host-idp_authz";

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

	async fn verify_secret(&self, _: &str, _: &str) -> Result<bool, DomainError> {
		Ok(false)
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
struct Decrypter(Mutex<Option<Result<Vec<u8>, DecryptError>>>);

#[async_trait]
impl RequestObjectDecrypter for Decrypter {
	async fn decrypt(&self, _: &str) -> Result<Vec<u8>, DecryptError> {
		self.0
			.lock()
			.unwrap()
			.clone()
			.unwrap_or(Err(DecryptError::Rejected))
	}
}

struct Published {
	keys: Value,
	down: AtomicBool,
}

#[async_trait]
impl IssuerKeys for Published {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("down"));
		}
		Ok(JwkSet(self.keys.clone()))
	}
}

#[derive(Default)]
struct Log(Mutex<Vec<(String, String)>>);

impl OperationLog for Log {
	fn error_page(&self, correlation_id: &str, reason: &str) {
		self.0
			.lock()
			.unwrap()
			.push((correlation_id.to_owned(), reason.to_owned()));
	}
}

fn client(id: &str, signer: &Signer) -> RegisteredClient {
	RegisteredClient {
		client_id: ClientId::parse(id).unwrap(),
		state: ClientState::Active,
		trust: ClientTrust::FirstParty,
		open_registration: false,
		tokens_invalid_before: None,
		redirect_uris: vec![CB.to_owned()],
		post_logout_redirect_uris: Vec::new(),
		grant_types: vec!["authorization_code".to_owned()],
		scopes: ScopeSet::parse("openid profile").unwrap(),
		auth_method: AuthMethod::SecretBasic,
		assertion_alg: None,
		keys: ClientKeys::Inline(json!({"keys": [signer.jwk]})),
		id_token_alg: SigningAlg::Rs256,
		id_token_encryption: None,
		userinfo_alg: None,
		userinfo_encryption: None,
		request_object_alg: Some(OptionalAlg::Signed(SigningAlg::Es256)),
	}
}

struct App {
	router: Router,
	store: InMemoryStore,
	directory: Arc<Directory>,
	decrypter: Arc<Decrypter>,
	issuer_keys: Arc<Published>,
	log: Arc<Log>,
	signer: Signer,
	issuer_signer: Signer,
}

struct Answer {
	status: StatusCode,
	headers: HeaderMap,
	body: String,
}

impl Answer {
	fn location(&self) -> &str {
		self.headers
			.get(header::LOCATION)
			.map_or("", |value| value.to_str().unwrap())
	}

	/// The parameters of a redirect to the client.
	fn param(&self, name: &str) -> Option<String> {
		let query = self.location().split_once('?')?.1;
		form_urlencoded::parse(query.as_bytes())
			.find(|(key, _)| key == name)
			.map(|(_, value)| value.into_owned())
	}

	fn assert_error(&self, error: &str, what: &str) {
		assert_eq!(self.status, StatusCode::SEE_OTHER, "{what}: {}", self.body);
		assert!(
			self.location().starts_with(&format!("{CB}?")),
			"{what}: {}",
			self.location()
		);
		assert_eq!(self.param("error").as_deref(), Some(error), "{what}");
		let description = self.param("error_description").unwrap();
		assert!(
			description
				.bytes()
				.all(|b| (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\'),
			"{what}: {description}"
		);
		assert!(self.headers.get(header::SET_COOKIE).is_none(), "{what}");
	}

	fn assert_page(&self, status: StatusCode, what: &str) {
		assert_eq!(self.status, status, "{what}: {}", self.location());
		assert!(self.headers.get(header::LOCATION).is_none(), "{what}");
		assert!(self.headers.get(header::SET_COOKIE).is_none(), "{what}");
		assert_eq!(
			self.headers[header::CONTENT_TYPE],
			"text/html; charset=utf-8",
			"{what}"
		);
		assert!(self.body.contains("Identificador de correlación"), "{what}");
	}

	fn assert_common_headers(&self) {
		assert_eq!(self.headers[header::CACHE_CONTROL], "no-store");
		assert_eq!(self.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
		assert_eq!(self.headers[header::REFERRER_POLICY], "no-referrer");
		assert_eq!(
			self.headers[header::STRICT_TRANSPORT_SECURITY],
			"max-age=31536000; includeSubDomains"
		);
		assert!(
			self.headers[header::CONTENT_SECURITY_POLICY]
				.to_str()
				.unwrap()
				.contains("frame-ancestors 'none'")
		);
	}
}

/// The base request of the stories; `changes` replace (`Some`) or remove
/// (`None`) a parameter.
fn request(changes: &[(&str, Option<&str>)]) -> Vec<(String, String)> {
	let mut pairs: Vec<(String, String)> = [
		("response_type", "code"),
		("client_id", "app-web"),
		("redirect_uri", CB),
		("state", "xyz"),
		("code_challenge", CHALLENGE),
		("code_challenge_method", "S256"),
	]
	.iter()
	.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
	.collect();
	for (name, value) in changes {
		pairs.retain(|(key, _)| key != name);
		if let Some(value) = value {
			pairs.push(((*name).to_owned(), (*value).to_owned()));
		}
	}
	pairs
}

fn encode(pairs: &[(String, String)]) -> String {
	form_urlencoded::Serializer::new(String::new())
		.extend_pairs(pairs)
		.finish()
}

impl App {
	async fn new() -> Self {
		let signer = Signer::new().await;
		let issuer_signer = Signer::new().await;
		let directory = Arc::new(Directory::default());
		let mut batch = client("svc-batch", &signer);
		batch.grant_types = vec!["client_credentials".to_owned()];
		directory
			.clients
			.lock()
			.unwrap()
			.extend([client("app-web", &signer), batch]);
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let jose = Arc::new(RustCryptoClientJose::new(Arc::new(OsEntropy)));
		let decrypter = Arc::new(Decrypter::default());
		let issuer_keys = Arc::new(Published {
			keys: json!({"keys": [issuer_signer.jwk]}),
			down: AtomicBool::new(false),
		});
		let crypto = ClientCrypto::new(
			jose.clone(),
			Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
		);
		let catalog = ResourceCatalog::new(
			[(API, "rs-api"), (BILLING, "rs-billing")]
				.map(|(uri, id)| {
					ResourceServer::new(
						ResourceUri::parse(uri).unwrap(),
						ClientId::parse(id).unwrap(),
					)
				})
				.to_vec(),
			&ResourceUri::parse(API).unwrap(),
		)
		.unwrap();
		let start = StartAuthorization::new(StartAuthorizationPorts {
			clients: directory.clone(),
			request_objects: RequestObjects::new(
				crypto,
				jose.clone(),
				decrypter.clone(),
				clock.clone(),
				ISSUER.to_owned(),
			),
			id_token_hints: IdTokenHints::new(jose, issuer_keys.clone(), ISSUER.to_owned()),
			resources: Arc::new(catalog),
			uow: Arc::new(store.clone()),
			interaction: Arc::new(SignInScreens),
			entropy: Arc::new(OsEntropy),
			clock,
			issuer: ISSUER.to_owned(),
		});
		let log = Arc::new(Log::default());
		let router = build_router(
			AuthorizeHttpState::new(Arc::new(start), Arc::new(OsEntropy)).with_log(log.clone()),
		);
		Self {
			router,
			store,
			directory,
			decrypter,
			issuer_keys,
			log,
			signer,
			issuer_signer,
		}
	}

	async fn send(&self, request: Request<Body>) -> Answer {
		let response = self.router.clone().oneshot(request).await.unwrap();
		let status = response.status();
		let headers = response.headers().clone();
		let body = response.into_body().collect().await.unwrap().to_bytes();
		Answer {
			status,
			headers,
			body: String::from_utf8_lossy(&body).into_owned(),
		}
	}

	async fn get_raw(&self, query: &str, cookie: Option<&str>) -> Answer {
		let mut builder = Request::builder().uri(format!("/authorize?{query}"));
		if let Some(cookie) = cookie {
			builder = builder.header(header::COOKIE, cookie);
		}
		self.send(builder.body(Body::empty()).unwrap()).await
	}

	async fn get(&self, pairs: &[(String, String)]) -> Answer {
		self.get_raw(&encode(pairs), None).await
	}

	async fn post(&self, pairs: &[(String, String)]) -> Answer {
		self.send(
			Request::builder()
				.method(Method::POST)
				.uri("/authorize")
				.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
				.body(Body::from(encode(pairs)))
				.unwrap(),
		)
		.await
	}

	async fn with(&self, changes: &[(&str, Option<&str>)]) -> Answer {
		self.get(&request(changes)).await
	}

	/// The stored parameters of an accepted request.
	async fn stored(&self, answer: &Answer) -> PendingRequestData {
		assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
		let id = answer
			.location()
			.strip_prefix("/signin/requests/")
			.unwrap_or_else(|| panic!("not accepted: {}", answer.location()));
		let id = PendingRequestId::parse(id).expect("an opaque identifier");
		self.store
			.open_request(&id.hash(), Timestamp::from_epoch_secs(T0 + 1))
			.await
			.unwrap()
			.expect("stored")
			.data()
			.clone()
	}

	async fn accepted(&self, changes: &[(&str, Option<&str>)]) -> RequestParameters {
		let answer = self.with(changes).await;
		self.stored(&answer).await.parameters
	}

	fn id_token(&self, signer: &Signer, exp: i64) -> String {
		signer.jws(&json!({"iss": ISSUER, "sub": SUB, "aud": "app-web",
			"iat": exp - 900, "exp": exp}))
	}
}

fn scopes(parameters: &RequestParameters) -> String {
	parameters.scopes.to_string()
}

fn cookie_of(answer: &Answer) -> String {
	answer.headers[header::SET_COOKIE]
		.to_str()
		.unwrap()
		.to_owned()
}

// FR-001, FR-004, FR-032, FR-144, D-01
#[tokio::test(flavor = "multi_thread")]
async fn a_valid_request_waits_for_the_user_by_get_and_by_post() {
	let app = App::new().await;
	let base = request(&[("nonce", Some("n-1"))]);
	for answer in [app.get(&base).await, app.post(&base).await] {
		let data = app.stored(&answer).await;
		answer.assert_common_headers();
		let cookie = cookie_of(&answer);
		for attribute in [
			"Path=/",
			"Max-Age=600",
			"HttpOnly",
			"Secure",
			"SameSite=Lax",
		] {
			assert!(cookie.contains(attribute), "{attribute}");
		}
		assert!(!cookie.contains("Domain"));
		let value = cookie
			.strip_prefix(&format!("{COOKIE}="))
			.and_then(|rest| rest.split(';').next())
			.unwrap();
		assert_eq!(data.browser, BrowserBinding::parse(value).unwrap().hash());
		assert!(!answer.location().contains(value));
		let parameters = data.parameters;
		assert_eq!(parameters.client_id.as_str(), "app-web");
		assert_eq!(parameters.redirect_uri.as_str(), CB);
		assert_eq!(parameters.state.unwrap().as_str(), "xyz");
		assert_eq!(parameters.nonce.unwrap().as_str(), "n-1");
		assert_eq!(parameters.code_challenge.as_str(), CHALLENGE);
		assert_eq!(data.completed_at, None);
	}
}

// D-01: one binding per browser, so two tabs do not overwrite each other
#[tokio::test(flavor = "multi_thread")]
async fn the_binding_cookie_of_the_browser_is_reused() {
	let app = App::new().await;
	let first = app.with(&[]).await;
	let pair = cookie_of(&first).split(';').next().unwrap().to_owned();
	let second = app.get_raw(&encode(&request(&[])), Some(&pair)).await;
	assert!(cookie_of(&second).starts_with(&pair));
	assert_eq!(
		app.stored(&first).await.browser,
		app.stored(&second).await.browser
	);
	assert_ne!(first.location(), second.location());
	let third = app
		.get_raw(&encode(&request(&[])), Some("__Host-idp_authz=short"))
		.await;
	assert!(!cookie_of(&third).starts_with(&pair));
}

// FR-002 to FR-006, BR-012, BR-013, BR-020
#[tokio::test(flavor = "multi_thread")]
async fn without_a_trusted_uri_the_error_page_is_shown() {
	let app = App::new().await;
	for changes in [
		&[("client_id", None)][..],
		&[("client_id", Some("app-fantasma"))],
		&[("client_id", Some(""))],
		&[("redirect_uri", None)],
		&[("redirect_uri", Some("https://app.yimall.co/callback/"))],
		&[("redirect_uri", Some("https://APP.yimall.co/callback"))],
		&[("redirect_uri", Some("https://app.yimall.co/callback?x=1"))],
		&[("redirect_uri", Some("http://app.yimall.co/callback"))],
		&[("redirect_uri", Some("https://evil.example.com/callback"))],
	] {
		for answer in [
			app.get(&request(changes)).await,
			app.post(&request(changes)).await,
		] {
			answer.assert_page(StatusCode::BAD_REQUEST, &format!("{changes:?}"));
			answer.assert_common_headers();
		}
	}
	// A repeated client_id or redirect_uri is never chosen from.
	for extra in [
		"client_id=app-web",
		"redirect_uri=https%3A%2F%2Fevil.example.com",
	] {
		let query = format!("{}&{extra}", encode(&request(&[])));
		app.get_raw(&query, None)
			.await
			.assert_page(StatusCode::BAD_REQUEST, extra);
	}
	for state in [ClientState::Suspended, ClientState::Revoked] {
		app.directory.clients.lock().unwrap()[0].state = state;
		app.with(&[])
			.await
			.assert_page(StatusCode::BAD_REQUEST, "inactive");
		// Not even an error of another parameter is redirected to it.
		app.with(&[("response_type", Some("token"))])
			.await
			.assert_page(StatusCode::BAD_REQUEST, "inactive with errors");
	}
}

// FR-006: generic text, the same identifier in the page and in the log
#[tokio::test(flavor = "multi_thread")]
async fn the_error_page_reveals_nothing_but_a_correlation_id() {
	let app = App::new().await;
	let answer = app
		.with(&[("redirect_uri", Some("https://evil.example.com/<script>"))])
		.await;
	answer.assert_page(StatusCode::BAD_REQUEST, "unregistered");
	let (id, reason) = app.log.0.lock().unwrap()[0].clone();
	assert_eq!(id.len(), 32);
	assert!(answer.body.contains(&id));
	assert_eq!(reason, "unregistered_redirect_uri");
	for secret in [
		"evil.example.com",
		"<script",
		"redirect",
		"client",
		"app-web",
		"xyz",
	] {
		assert!(!answer.body.contains(secret), "{secret}");
	}
}

// FR-001: a body that cannot be read, FR-121: the registry does not answer
#[tokio::test(flavor = "multi_thread")]
async fn unreadable_bodies_and_an_unknown_client_state_show_the_page() {
	let app = App::new().await;
	let body = |content_type: &str, body: String| {
		Request::builder()
			.method(Method::POST)
			.uri("/authorize")
			.header(header::CONTENT_TYPE, content_type)
			.body(Body::from(body))
			.unwrap()
	};
	app.send(body("application/json", "{}".to_owned()))
		.await
		.assert_page(StatusCode::BAD_REQUEST, "json");
	let huge = format!("state={}", "a".repeat(300 * 1024));
	let answer = app
		.send(body("application/x-www-form-urlencoded", huge))
		.await;
	answer.assert_page(StatusCode::PAYLOAD_TOO_LARGE, "too large");
	answer.assert_common_headers();
	app.directory.down.store(true, Ordering::SeqCst);
	app.with(&[])
		.await
		.assert_page(StatusCode::SERVICE_UNAVAILABLE, "registry down");
	let other = app
		.send(
			Request::builder()
				.method(Method::PUT)
				.uri("/authorize")
				.body(Body::empty())
				.unwrap(),
		)
		.await;
	assert_eq!(other.status, StatusCode::METHOD_NOT_ALLOWED);
	other.assert_common_headers();
}

// FR-007 to FR-016, FR-019, FR-020, FR-029, FR-123, BR-001, BR-002
#[tokio::test(flavor = "multi_thread")]
async fn other_errors_are_redirected_with_the_state() {
	let app = App::new().await;
	let long = "a".repeat(513);
	let challenge = |value: &str| value.to_owned();
	let short = challenge(&CHALLENGE[..42]);
	let longer = format!("{CHALLENGE}a");
	let plus = format!("{}+", &CHALLENGE[..42]);
	let padded = format!("{}=", &CHALLENGE[..42]);
	let cases: Vec<(&str, Option<&str>, &str)> = vec![
		("response_type", None, "invalid_request"),
		("response_type", Some("token"), "unsupported_response_type"),
		(
			"response_type",
			Some("id_token"),
			"unsupported_response_type",
		),
		(
			"response_type",
			Some("code id_token"),
			"unsupported_response_type",
		),
		("response_mode", Some("fragment"), "invalid_request"),
		("response_mode", Some("form_post"), "invalid_request"),
		("code_challenge", None, "invalid_request"),
		("code_challenge", Some(&short), "invalid_request"),
		("code_challenge", Some(&longer), "invalid_request"),
		("code_challenge", Some(&plus), "invalid_request"),
		("code_challenge", Some(&padded), "invalid_request"),
		("code_challenge_method", None, "invalid_request"),
		("code_challenge_method", Some("plain"), "invalid_request"),
		("code_challenge_method", Some("S512"), "invalid_request"),
		("max_age", Some("-1"), "invalid_request"),
		("max_age", Some("abc"), "invalid_request"),
		("max_age", Some("1.5"), "invalid_request"),
		("prompt", Some("forzar"), "invalid_request"),
		("prompt", Some("none login"), "invalid_request"),
		("prompt", Some("none create"), "invalid_request"),
		("prompt", Some("none consent"), "invalid_request"),
		("claims", Some("{\"userinfo\":"), "invalid_request"),
		("claims", Some("[1, 2]"), "invalid_request"),
		(
			"claims",
			Some("{\"userinfo\":{\"a\\u0000\":null}}"),
			"invalid_request",
		),
		(
			"claims",
			Some("{\"id_token\":{\"acr\":{\"value\":\"a\\nb\"}}}"),
			"invalid_request",
		),
		("nonce", Some(&long), "invalid_request"),
		("nonce", Some("a\u{0}b"), "invalid_request"),
		("login_hint", Some(&long), "invalid_request"),
		("login_hint", Some("a\nb"), "invalid_request"),
		("unknown", Some("a\rb"), "invalid_request"),
		("scope", Some("email offline_access"), "invalid_scope"),
		("scope", Some("   "), "invalid_scope"),
		("scope", Some("bad\"scope"), "invalid_scope"),
		("resource", Some("/api"), "invalid_target"),
		(
			"resource",
			Some("https://api.yimall.co#seccion"),
			"invalid_target",
		),
		(
			"resource",
			Some("https://otro.example.com"),
			"invalid_target",
		),
		(
			"request_uri",
			Some("https://app.yimall.co/ro/123"),
			"request_uri_not_supported",
		),
	];
	for (name, value, error) in cases {
		let what = format!("{name}={value:?}");
		let answer = app.with(&[(name, value)]).await;
		answer.assert_error(error, &what);
		answer.assert_common_headers();
		assert_eq!(answer.param("state").as_deref(), Some("xyz"), "{what}");
	}
	app.get(&request(&[("client_id", Some("svc-batch"))]))
		.await
		.assert_error("unauthorized_client", "grant");
	assert_eq!(app.store.audit_events().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_parameters_are_an_invalid_request_except_resource() {
	let app = App::new().await;
	for extra in ["scope=openid&scope=openid", "nonce=&nonce=", "x=1&x=2"] {
		let query = format!("{}&{extra}", encode(&request(&[])));
		let answer = app.get_raw(&query, None).await;
		answer.assert_error("invalid_request", extra);
		assert_eq!(answer.param("state").as_deref(), Some("xyz"));
	}
	// Two states: neither is echoed.
	let query = format!("{}&state=other", encode(&request(&[])));
	let answer = app.get_raw(&query, None).await;
	answer.assert_error("invalid_request", "state");
	assert_eq!(answer.param("state"), None);
}

// FR-123, «si la solicitud lo traía»
#[tokio::test(flavor = "multi_thread")]
async fn the_state_is_echoed_only_when_it_can_be() {
	let app = App::new().await;
	let long = "a".repeat(513);
	let answer = app.with(&[("state", Some(&long))]).await;
	answer.assert_error("invalid_request", "513");
	assert_eq!(answer.param("state"), Some(long));
	for bad in ["a\u{7}".to_owned(), "a".repeat(4097)] {
		let answer = app.with(&[("state", Some(&bad))]).await;
		answer.assert_error("invalid_request", "unechoable");
		assert_eq!(answer.param("state"), None);
	}
	let answer = app.with(&[("state", None), ("max_age", Some("x"))]).await;
	answer.assert_error("invalid_request", "no state");
	assert_eq!(answer.param("state"), None);
	let answer = app
		.with(&[("state", Some("a b&c=#ñ")), ("max_age", Some("x"))])
		.await;
	assert_eq!(answer.param("state").as_deref(), Some("a b&c=#ñ"));
}

// RFC 6749, 3.1.2: the query of the registered URI is kept as it is
#[tokio::test(flavor = "multi_thread")]
async fn the_query_of_the_redirect_uri_is_preserved() {
	let app = App::new().await;
	let registered = "https://app.yimall.co/callback?tenant=a%20b&x";
	app.directory.clients.lock().unwrap()[0]
		.redirect_uris
		.push(registered.to_owned());
	let answer = app
		.with(&[("redirect_uri", Some(registered)), ("max_age", Some("x"))])
		.await;
	assert!(
		answer
			.location()
			.starts_with(&format!("{registered}&error=invalid_request&")),
		"{}",
		answer.location()
	);
	let uri = RedirectUri::restore("com.example.app:/cb?").unwrap();
	let code = AuthorizationCodeValue::from_entropy([1; 32]);
	let redirect = ClientRedirect::code(&uri, Some("s"), &code, ISSUER);
	assert_eq!(
		redirect.location(),
		format!(
			"com.example.app:/cb?code={}&state=s&iss={}",
			code.expose(),
			"https%3A%2F%2Fidp.yimall.co"
		)
	);
	assert!(!format!("{redirect:?}").contains(code.expose()));
}

// US-002 accepted values
#[tokio::test(flavor = "multi_thread")]
async fn admitted_values_are_kept_in_the_pending_request() {
	let app = App::new().await;
	let exact = "é".repeat(512);
	let parameters = app
		.accepted(&[("state", Some(&exact)), ("nonce", Some(&exact))])
		.await;
	assert_eq!(parameters.state.unwrap().as_str(), exact);
	for max_age in [0, 300] {
		let parameters = app
			.accepted(&[("max_age", Some(&max_age.to_string()))])
			.await;
		assert_eq!(parameters.max_age.unwrap().secs(), max_age);
	}
	for prompt in ["create", "login consent", "select_account", "none"] {
		let parameters = app.accepted(&[("prompt", Some(prompt))]).await;
		let kept: Vec<&str> = parameters.prompt.iter().map(|p| p.as_str()).collect();
		assert_eq!(kept.join(" "), prompt);
	}
	app.accepted(&[("response_mode", Some("query")), ("unknown", Some("1"))])
		.await;
	let claims = "{\n\t\"id_token\": {\"acr\": {\"essential\": true}}\n}";
	let parameters = app.accepted(&[("claims", Some(claims))]).await;
	assert_eq!(parameters.claims.id_token[0].name, "acr");
	let parameters = app.accepted(&[("login_hint", Some("ana@yimall.co"))]).await;
	assert_eq!(parameters.login_hint.as_deref(), Some("ana@yimall.co"));
}

// FR-017, FR-018, FR-021, US-003
#[tokio::test(flavor = "multi_thread")]
async fn scopes_are_trimmed_and_resources_resolved() {
	let app = App::new().await;
	let parameters = app
		.accepted(&[("scope", Some("openid profile email"))])
		.await;
	assert_eq!(scopes(&parameters), "openid profile");
	assert_eq!(parameters.resources.to_strings(), [API]);
	assert_eq!(scopes(&app.accepted(&[]).await), "openid profile");
	// `resource` may repeat (RFC 8707).
	let mut both = request(&[]);
	both.push(("resource".to_owned(), API.to_owned()));
	both.push(("resource".to_owned(), BILLING.to_owned()));
	let answer = app.get(&both).await;
	let parameters = app.stored(&answer).await.parameters;
	assert_eq!(parameters.resources.to_strings(), [API, BILLING]);
}

// FR-031, BR-016, decision D-09
#[tokio::test(flavor = "multi_thread")]
async fn acr_values_keeps_only_the_admitted_ones() {
	let app = App::new().await;
	for (raw, expected) in [
		("mfa gold", vec![Acr::Mfa]),
		("pwd mfa", vec![Acr::Pwd, Acr::Mfa]),
		("gold silver", Vec::new()),
	] {
		let parameters = app.accepted(&[("acr_values", Some(raw))]).await;
		assert_eq!(parameters.acr_values, expected, "{raw}");
	}
	let essential = r#"{"id_token":{"acr":{"essential":true,"values":["mfa"]}}}"#;
	let parameters = app
		.accepted(&[("acr_values", Some("pwd")), ("claims", Some(essential))])
		.await;
	assert_eq!(parameters.acr_values, [Acr::Mfa]);
}

// FR-030, FR-121
#[tokio::test(flavor = "multi_thread")]
async fn the_id_token_hint_must_be_of_this_issuer() {
	let app = App::new().await;
	for exp in [T0 + 900, T0 - 172_800] {
		let hint = app.id_token(&app.issuer_signer, exp);
		let parameters = app.accepted(&[("id_token_hint", Some(&hint))]).await;
		assert_eq!(parameters.id_token_hint_sub.unwrap().as_str(), SUB);
	}
	let foreign = app.id_token(&app.signer, T0 + 900);
	let mut tampered = app.id_token(&app.issuer_signer, T0 + 900);
	tampered.truncate(tampered.len() - 4);
	for bad in [foreign, tampered, "abc.def".to_owned()] {
		app.with(&[("id_token_hint", Some(&bad))])
			.await
			.assert_error("invalid_request", "hint");
	}
	app.issuer_keys.down.store(true, Ordering::SeqCst);
	let hint = app.id_token(&app.issuer_signer, T0 + 900);
	app.with(&[("id_token_hint", Some(&hint))])
		.await
		.assert_error("temporarily_unavailable", "keys down");
}

// FR-027, FR-028, US-004
#[tokio::test(flavor = "multi_thread")]
async fn a_request_object_supersedes_the_query() {
	let app = App::new().await;
	app.directory.clients.lock().unwrap()[0].scopes =
		ScopeSet::parse("openid profile email").unwrap();
	let object = app.signer.jws(&json!({
		"client_id": "app-web", "response_type": "code", "iss": "app-web", "aud": ISSUER,
		"scope": "openid email", "state": "ro-1", "max_age": 60, "resource": [BILLING],
		"claims": {"userinfo": {"email": null}},
	}));
	let changes = [
		("scope", Some("openid profile")),
		("state", Some("q-1")),
		("resource", Some(API)),
		("request", Some(object.as_str())),
	];
	let parameters = app.accepted(&changes).await;
	assert_eq!(scopes(&parameters), "openid email");
	assert_eq!(parameters.state.unwrap().as_str(), "ro-1");
	assert_eq!(parameters.max_age.unwrap().secs(), 60);
	assert_eq!(parameters.resources.to_strings(), [BILLING]);
	assert_eq!(parameters.claims.userinfo[0].name, "email");
	// Its own errors are redirected with its state.
	let object = app.signer.jws(&json!({"state": "ro-2", "max_age": -1}));
	let answer = app.with(&[("request", Some(&object))]).await;
	answer.assert_error("invalid_request", "max_age in the object");
	assert_eq!(answer.param("state").as_deref(), Some("ro-2"));
}

// The redirect_uri of an object is checked like any other (FR-004)
#[tokio::test(flavor = "multi_thread")]
async fn the_redirect_uri_of_a_request_object_is_also_checked() {
	let app = App::new().await;
	let inside = app.signer.jws(&json!({"redirect_uri": CB}));
	app.accepted(&[("redirect_uri", None), ("request", Some(&inside))])
		.await;
	for evil in [json!("https://evil.example.com/cb"), json!(7)] {
		let object = app.signer.jws(&json!({ "redirect_uri": evil }));
		let answer = app.with(&[("request", Some(&object))]).await;
		if evil.is_string() {
			answer.assert_page(StatusCode::BAD_REQUEST, "evil uri in the object");
		} else {
			answer.assert_error("invalid_request_object", "uri of a wrong type");
		}
	}
	// Without a trusted URI, a bad object cannot be redirected anywhere.
	app.with(&[("redirect_uri", None), ("request", Some("abc.def"))])
		.await
		.assert_page(StatusCode::BAD_REQUEST, "bad object without uri");
}

// FR-024 to FR-027, FR-121, FR-122
#[tokio::test(flavor = "multi_thread")]
async fn invalid_request_objects_are_redirected() {
	let app = App::new().await;
	let stranger = Signer::new().await;
	for (what, object) in [
		("foreign key", stranger.jws(&json!({}))),
		(
			"other client",
			app.signer.jws(&json!({"client_id": "otra-app"})),
		),
		(
			"other type",
			app.signer.jws(&json!({"response_type": "token"})),
		),
		("not a JWT", "abc.def".to_owned()),
		("wrong type", app.signer.jws(&json!({"scope": ["openid"]}))),
		("null", app.signer.jws(&json!({"state": null}))),
		("undecryptable", "a.b.c.d.e".to_owned()),
	] {
		let answer = app.with(&[("request", Some(&object))]).await;
		answer.assert_error("invalid_request_object", what);
		assert_eq!(answer.param("state").as_deref(), Some("xyz"), "{what}");
	}
	// 64 KB plus one byte; only a POST can carry it.
	let answer = app
		.post(&request(&[("request", Some(&"a".repeat(64 * 1024 + 1)))]))
		.await;
	answer.assert_error("invalid_request_object", "too big");

	let nested = app.signer.jws(&json!({"state": "enc"}));
	*app.decrypter.0.lock().unwrap() = Some(Ok(nested.into_bytes()));
	let parameters = app.accepted(&[("request", Some("a.b.c.d.e"))]).await;
	assert_eq!(parameters.state.unwrap().as_str(), "enc");
	*app.decrypter.0.lock().unwrap() = Some(Err(DecryptError::Unavailable));
	app.with(&[("request", Some("a.b.c.d.e"))])
		.await
		.assert_error("temporarily_unavailable", "decrypter down");
}

// FR-121, BR-027: nothing half done
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_cannot_be_saved_is_temporarily_unavailable() {
	let app = App::new().await;
	app.store.fail_next_commit();
	let answer = app.with(&[]).await;
	answer.assert_error("temporarily_unavailable", "commit");
	assert_eq!(answer.param("state").as_deref(), Some("xyz"));
}
