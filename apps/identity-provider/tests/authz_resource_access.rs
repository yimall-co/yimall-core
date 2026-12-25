//! `/userinfo` (US-013), `/revoke` (US-014), `/introspect` (US-015), the
//! internal introspection (FR-137) and the client membership (FR-141): the
//! real signer of `key-management` and the in-memory and PostgreSQL storage
//! (the latter only with `TEST_DATABASE_URL`, also read from `.env.local`;
//! each test in its own temporary schema).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use http_body_util::BodyExt;
use identity_provider::app::{KeyManagement, KeyManagementAdapters};
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::*;
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::acl::{
	KeyManagementIssuerKeys, KeyManagementSigner,
};
use identity_provider::authorization::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::authorization::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresOutboxStore, PostgresQueries, PostgresUnitOfWork,
	connect_pool_in_schema, migrate,
};
use identity_provider::authorization::infrastructure::{
	CachingClientKeys, OsEntropy, RustCryptoClientJose,
};
use identity_provider::authorization::interface::http::*;
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::key_management::application::PublishedJwks;
use identity_provider::key_management::application::ports::{JoseCrypto, KeyGenerator};
use identity_provider::key_management::domain::{Algorithm, ContentEncryption, PrivateKeyDer};
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::key_management::infrastructure::crypto::{
	RustCryptoJose, RustCryptoKeyGenerator,
};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::{DomainError, Timestamp};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

const T0: i64 = 1_800_000_000;
const ISSUER: &str = "https://idp.yimall.co";
const API: &str = "https://api.yimall.co";
const BILLING: &str = "https://billing.yimall.co";
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const OTHER_SUB: &str = "1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed";
const SECRET: &str = "secret";

// ---- Dependencies -----------------------------------------------------------

#[derive(Default)]
struct Clients {
	all: Mutex<Vec<RegisteredClient>>,
	down: AtomicBool,
}

#[async_trait]
impl ClientDirectory for Clients {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("registry down"));
		}
		Ok(self
			.all
			.lock()
			.unwrap()
			.iter()
			.find(|client| client.client_id.as_str() == client_id)
			.cloned())
	}

	async fn verify_secret(&self, _: &str, secret: &str) -> Result<bool, DomainError> {
		Ok(secret == SECRET)
	}
}

#[derive(Default)]
struct Accounts {
	inactive: AtomicBool,
	down: AtomicBool,
}

#[async_trait]
impl AccountDirectory for Accounts {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("accounts down"));
		}
		Ok(Some(Account {
			sub: sub.clone(),
			status: if self.inactive.load(Ordering::SeqCst) {
				AccountStatus::Inactive(AccountState::Deactivated)
			} else {
				AccountStatus::Active
			},
			claims: ProfileClaims {
				email: "ana@yimall.co".to_owned(),
				email_verified: true,
				name: "Ana Diaz".to_owned(),
				given_name: "Ana".to_owned(),
				family_name: "Diaz".to_owned(),
				birthdate: "1990-04-15".to_owned(),
				preferred_username: None,
				updated_at: Timestamp::from_epoch_secs(T0 - 3600),
			},
		}))
	}
}

/// The published keys, which the test can make unavailable.
struct Keys {
	real: KeyManagementIssuerKeys,
	down: AtomicBool,
}

#[async_trait]
impl IssuerKeys for Keys {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("no keys"));
		}
		self.real.published().await
	}
}

struct NoFetch;

#[async_trait]
impl JwksFetcher for NoFetch {
	async fn fetch(&self, _: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		Err(DomainError::unavailable("no network"))
	}
}

// ---- Backends ---------------------------------------------------------------

enum Probe {
	Memory(InMemoryStore),
	Postgres(PgSchema),
}

struct Backend {
	uow: Arc<dyn UnitOfWork>,
	tokens: Arc<dyn TokenQueries>,
	outbox: Arc<dyn OutboxStore>,
	probe: Probe,
}

impl Backend {
	fn memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			uow: Arc::new(store.clone()),
			tokens: Arc::new(store.clone()),
			outbox: Arc::new(store.outbox()),
			probe: Probe::Memory(store),
		}
	}

	async fn postgres(test: &str) -> Option<Self> {
		let schema = PgSchema::create(test).await?;
		migrate(&schema.pool).await.expect("migrations");
		let queries = PostgresQueries::new(schema.pool.clone());
		Some(Self {
			uow: Arc::new(PostgresUnitOfWork::new(schema.pool.clone())),
			tokens: Arc::new(queries),
			outbox: Arc::new(PostgresOutboxStore::new(schema.pool.clone())),
			probe: Probe::Postgres(schema),
		})
	}

	async fn audit_types(&self) -> Vec<String> {
		match &self.probe {
			Probe::Memory(store) => store
				.audit_events()
				.iter()
				.map(|e| e.event_type())
				.collect(),
			Probe::Postgres(pg) => pg
				.pool
				.connection()
				.query_all_raw(Statement::from_string(
					DbBackend::Postgres,
					"SELECT event_type FROM audit_events ORDER BY id",
				))
				.await
				.unwrap()
				.iter()
				.map(|row| row.try_get_by_index::<String>(0).unwrap())
				.collect(),
		}
	}

	async fn published(&self) -> Vec<(String, Value)> {
		self.outbox
			.pending()
			.await
			.unwrap()
			.into_iter()
			.map(|p| (p.message.event_type, p.message.payload))
			.collect()
	}
}

struct PgSchema {
	url: String,
	name: String,
	pool: PgPool,
}

impl PgSchema {
	async fn create(test: &str) -> Option<Self> {
		let _ = dotenvy::from_filename(".env.local");
		let Some(url) = std::env::var("TEST_DATABASE_URL")
			.ok()
			.filter(|url| !url.is_empty())
		else {
			eprintln!("SKIPPED: {test}: TEST_DATABASE_URL is not set");
			return None;
		};
		let mut random = [0_u8; 8];
		getrandom::fill(&mut random).unwrap();
		let name = format!("idp_authz_test_{:016x}", u64::from_be_bytes(random));
		let pool = connect_pool_in_schema(
			&url,
			&name,
			PoolSettings {
				max_size: 16,
				connection_timeout: Duration::from_secs(10),
			},
		)
		.await
		.expect("pool");
		Some(Self { url, name, pool })
	}
}

impl Drop for PgSchema {
	fn drop(&mut self) {
		let (url, name) = (self.url.clone(), self.name.clone());
		let _ = std::thread::spawn(move || {
			let runtime = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.unwrap();
			runtime.block_on(async {
				if let Ok(admin) = Database::connect(url).await {
					let _ = admin
						.execute_unprepared(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
						.await;
				}
			});
		})
		.join();
	}
}

// ---- World ------------------------------------------------------------------

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn client_id(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

fn client(id: &str) -> RegisteredClient {
	RegisteredClient {
		client_id: client_id(id),
		state: ClientState::Active,
		trust: ClientTrust::FirstParty,
		open_registration: false,
		tokens_invalid_before: None,
		redirect_uris: Vec::new(),
		post_logout_redirect_uris: Vec::new(),
		grant_types: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
		scopes: ScopeSet::parse("openid profile email offline_access").unwrap(),
		auth_method: AuthMethod::SecretBasic,
		assertion_alg: None,
		keys: ClientKeys::None,
		id_token_alg: SigningAlg::Es256,
		id_token_encryption: None,
		userinfo_alg: None,
		userinfo_encryption: None,
		request_object_alg: None,
	}
}

struct World {
	backend: Backend,
	clients: Arc<Clients>,
	accounts: Arc<Accounts>,
	keys: Arc<Keys>,
	clock: Arc<ManualClock>,
	issuer: Arc<TokenIssuer>,
	signer: Arc<KeyManagementSigner>,
	introspection: Arc<Introspection>,
	membership: ClientMembership,
	router: Router,
}

async fn world(backend: Backend) -> World {
	let master = STANDARD.encode([7_u8; 32]);
	let config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone())
	});
	let adapters = KeyManagementAdapters::in_memory(&config);
	let queries = adapters.queries.clone();
	let km = KeyManagement::start(adapters).await.unwrap();
	let keys = Arc::new(Keys {
		real: KeyManagementIssuerKeys::new(Arc::new(PublishedJwks::new(queries))),
		down: AtomicBool::new(false),
	});
	let signer = Arc::new(KeyManagementSigner::new(km.signer.clone()));
	let mut public_app = client("app-pub");
	public_app.auth_method = AuthMethod::None;
	let mut public_rs = client("rs-public");
	public_rs.auth_method = AuthMethod::None;
	let clients = Arc::new(Clients::default());
	clients.all.lock().unwrap().extend([
		client("app-web"),
		client("app-otra"),
		client("rs-api"),
		client("rs-billing"),
		public_app,
		public_rs,
	]);
	let accounts = Arc::new(Accounts::default());
	let clock = Arc::new(ManualClock::new(at(10)));
	let entropy = Arc::new(OsEntropy);
	let jose = Arc::new(RustCryptoClientJose::new(entropy.clone()));
	let crypto = ClientCrypto::new(
		jose.clone(),
		Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
	);
	let issuer = Arc::new(TokenIssuer::new(
		signer.clone(),
		crypto.clone(),
		entropy,
		ISSUER.to_owned(),
	));
	let inspector = Arc::new(AccessTokenInspector::new(AccessTokenInspectorPorts {
		jose,
		keys: keys.clone(),
		tokens: backend.tokens.clone(),
		clients: clients.clone(),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
	}));
	let test_signer = signer.clone();
	let authenticator = Arc::new(ClientAuthenticator::new(ClientAuthenticatorPorts {
		clients: clients.clone(),
		crypto: crypto.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
		token_endpoint: format!("{ISSUER}/token"),
	}));
	let userinfo = Arc::new(UserInfo::new(UserInfoPorts {
		inspector: inspector.clone(),
		accounts: accounts.clone(),
		signer,
		crypto,
	}));
	let revocation = Arc::new(TokenRevocation::new(TokenRevocationPorts {
		authenticator: authenticator.clone(),
		inspector: inspector.clone(),
		tokens: backend.tokens.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
	}));
	let introspection = Arc::new(Introspection::new(IntrospectionPorts {
		inspector,
		accounts: accounts.clone(),
	}));
	let resources = ResourceCatalog::new(
		[
			(API, "rs-api"),
			(BILLING, "rs-billing"),
			("https://public.yimall.co", "rs-public"),
		]
		.map(|(uri, id)| ResourceServer::new(ResourceUri::parse(uri).unwrap(), client_id(id)))
		.to_vec(),
		&ResourceUri::parse(API).unwrap(),
	)
	.unwrap();
	let endpoint = Arc::new(IntrospectionEndpoint::new(IntrospectionEndpointPorts {
		authenticator,
		introspection: introspection.clone(),
		resources,
	}));
	let router = build_userinfo_router(UserInfoHttpState::new(userinfo))
		.merge(build_revocation_router(RevocationHttpState::new(
			revocation,
		)))
		.merge(build_introspection_router(IntrospectionHttpState::new(
			endpoint,
		)));
	let membership = ClientMembership::new(backend.tokens.clone(), clients.clone(), clock.clone());
	World {
		backend,
		clients,
		accounts,
		keys,
		clock,
		issuer,
		signer: test_signer,
		introspection,
		membership,
		router,
	}
}

/// What a test wants issued.
struct Spec {
	client: &'static str,
	sub: Option<&'static str>,
	scopes: &'static str,
	userinfo_claims: &'static [&'static str],
	family: Option<String>,
}

impl Default for Spec {
	fn default() -> Self {
		Self {
			client: "app-web",
			sub: Some(SUB),
			scopes: "openid profile email",
			userinfo_claims: &[],
			family: None,
		}
	}
}

struct Answer {
	status: StatusCode,
	headers: HeaderMap,
	body: Vec<u8>,
}

impl Answer {
	fn json(&self) -> Value {
		serde_json::from_slice(&self.body).expect("JSON body")
	}

	fn challenge(&self) -> &str {
		self.headers
			.get(header::WWW_AUTHENTICATE)
			.map_or("", |v| v.to_str().unwrap())
	}

	fn content_type(&self) -> &str {
		self.headers
			.get(header::CONTENT_TYPE)
			.map_or("", |v| v.to_str().unwrap())
	}
}

fn authentication(sub: &str) -> UserAuthentication {
	UserAuthentication {
		sub: Subject::parse(sub).unwrap(),
		auth_time: at(-60),
		acr: Acr::Mfa,
		amr: Amr::new(vec!["pwd".into(), "otp".into(), "mfa".into()]).unwrap(),
		sid: SessionId::parse("s-1").unwrap(),
	}
}

fn resources() -> ResourceSet {
	ResourceSet::new([ResourceUri::parse(API).unwrap()]).unwrap()
}

fn basic(client: &str, secret: &str) -> String {
	format!("Basic {}", STANDARD.encode(format!("{client}:{secret}")))
}

impl World {
	fn update(&self, id: &str, change: impl Fn(&mut RegisteredClient)) {
		for client in self.clients.all.lock().unwrap().iter_mut() {
			if client.client_id.as_str() == id {
				change(client);
			}
		}
	}

	/// A recorded and signed access token.
	async fn token(&self, spec: Spec) -> String {
		self.issued(spec).await.access_token
	}

	async fn issued(&self, spec: Spec) -> IssuedTokens {
		let client = self.clients.find(spec.client).await.unwrap().unwrap();
		let scopes = ScopeSet::parse(spec.scopes).unwrap();
		let claims = RequestedClaims {
			userinfo: spec
				.userinfo_claims
				.iter()
				.map(|name| RequestedClaim {
					name: (*name).to_owned(),
					essential: false,
					values: Vec::new(),
				})
				.collect(),
			id_token: Vec::new(),
		};
		let resources = resources();
		let authentication = spec.sub.map(authentication);
		let profile = self
			.accounts
			.find(&Subject::parse(SUB).unwrap())
			.await
			.unwrap()
			.unwrap()
			.claims;
		let origin = match spec.sub {
			Some(_) => AccessTokenOrigin::AuthorizationCode {
				code: AuthorizationCodeValue::from_entropy([9; 32]).hash(),
				family: spec.family.map(|id| FamilyId::parse(&id).unwrap()),
			},
			None => AccessTokenOrigin::ClientCredentials,
		};
		let mut tx = self.backend.uow.begin().await.unwrap();
		let grant = TokenGrant {
			client: &client,
			scopes: &scopes,
			resources: &resources,
			claims: &claims,
			origin,
			user: authentication.as_ref().map(|authentication| UserGrant {
				authentication,
				profile: &profile,
				nonce: None,
			}),
		};
		let issued = self
			.issuer
			.issue(tx.as_mut(), grant, at(0), &AuditContext::default())
			.await
			.unwrap();
		tx.commit().await.unwrap();
		issued
	}

	/// What no grant issues: the issuer in `aud` without `openid`.
	async fn token_without_openid(&self, jti: &Jti) -> String {
		let mut record = AccessToken::issue(
			NewAccessToken {
				jti: jti.clone(),
				client_id: client_id("app-web"),
				subject: TokenSubject::User(Subject::parse(SUB).unwrap()),
				scopes: ScopeSet::parse("profile").unwrap(),
				audience: Audience::restore(vec![API.to_owned(), ISSUER.to_owned()]).unwrap(),
				origin: AccessTokenOrigin::ClientCredentials,
				authentication: Some(authentication(SUB)),
				claims: RequestedClaims::default(),
				id_token_jti: None,
			},
			at(0),
		);
		record.pull_events();
		let mut tx = self.backend.uow.begin().await.unwrap();
		tx.access_tokens().insert(&record).await.unwrap();
		tx.commit().await.unwrap();
		let claims = json!({"iss": ISSUER, "jti": jti.as_str(), "exp": T0 + 900});
		self.signer
			.sign(
				SigningAlg::Rs256,
				Some("at+jwt"),
				claims.to_string().as_bytes(),
			)
			.await
			.unwrap()
	}

	async fn access(&self) -> String {
		self.token(Spec::default()).await
	}

	/// A family of `client`; returns its identifier and current token.
	async fn family(&self, id: &str, client: &str, seed: u8) -> String {
		let value = RefreshTokenValue::from_entropy([seed; 32]);
		let family = RefreshFamily::start(
			NewRefreshFamily {
				id: FamilyId::parse(id).unwrap(),
				client_id: client_id(client),
				scopes: ScopeSet::parse("openid offline_access").unwrap(),
				resources: resources(),
				claims: RequestedClaims::default(),
				authentication: authentication(SUB),
				code: AuthorizationCodeValue::from_entropy([seed; 32]).hash(),
				token: value.hash(),
			},
			at(0),
		);
		let mut tx = self.backend.uow.begin().await.unwrap();
		tx.refresh_families().insert(&family).await.unwrap();
		tx.commit().await.unwrap();
		value.expose().to_owned()
	}

	async fn family_revoked(&self, token: &str) -> Option<RevocationCause> {
		let hash = RefreshTokenValue::parse(token).unwrap().hash();
		let family = self.backend.tokens.family_of_token(&hash).await.unwrap();
		family.unwrap().data().revocation.map(|r| r.cause)
	}

	async fn send(&self, request: Request<Body>) -> Answer {
		let mut request = request;
		request.extensions_mut().insert(ConnectInfo(
			"203.0.113.10:5000".parse::<SocketAddr>().unwrap(),
		));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let status = response.status();
		let headers = response.headers().clone();
		let body = response.into_body().collect().await.unwrap().to_bytes();
		Answer {
			status,
			headers,
			body: body.to_vec(),
		}
	}

	async fn userinfo(&self, token: &str) -> Answer {
		self.send(
			Request::builder()
				.uri("/userinfo")
				.header(header::AUTHORIZATION, format!("Bearer {token}"))
				.body(Body::empty())
				.unwrap(),
		)
		.await
	}

	async fn form(&self, path: &str, authorization: &str, pairs: &[(&str, &str)]) -> Answer {
		let body = form_urlencoded::Serializer::new(String::new())
			.extend_pairs(pairs)
			.finish();
		let mut request = Request::builder()
			.method(Method::POST)
			.uri(path)
			.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
		if !authorization.is_empty() {
			request = request.header(header::AUTHORIZATION, authorization);
		}
		self.send(request.body(Body::from(body)).unwrap()).await
	}

	async fn revoke(&self, client: &str, pairs: &[(&str, &str)]) -> Answer {
		self.form("/revoke", &basic(client, SECRET), pairs).await
	}

	async fn introspect(&self, client: &str, token: &str) -> Answer {
		self.form("/introspect", &basic(client, SECRET), &[("token", token)])
			.await
	}

	async fn active(&self, token: &str) -> bool {
		self.introspection.internal(token).await.unwrap().is_some()
	}

	async fn membership_of(&self, sub: &str) -> Vec<String> {
		self.membership
			.clients_of(&Subject::parse(sub).unwrap())
			.await
			.unwrap()
			.iter()
			.map(|c| c.as_str().to_owned())
			.collect()
	}
}

fn jwt_claims(jwt: &str) -> Value {
	let payload = jwt.split('.').nth(1).unwrap();
	serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap()
}

fn tampered(jwt: &str) -> String {
	let (head, signature) = jwt.rsplit_once('.').unwrap();
	let first = if signature.starts_with('A') { "B" } else { "A" };
	format!("{head}.{first}{}", &signature[1..])
}

fn assert_security_headers(answer: &Answer) {
	assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(answer.headers["x-content-type-options"], "nosniff");
	assert!(answer.headers.contains_key("strict-transport-security"));
	assert!(answer.headers.contains_key("content-security-policy"));
}

// ---- Userinfo ---------------------------------------------------------------

/// FR-081, FR-085, FR-144.
async fn userinfo_takes_the_token_in_the_header_or_in_the_body(w: World) {
	let token = w.access().await;
	let expected = json!({
		"sub": SUB, "name": "Ana Diaz", "given_name": "Ana", "family_name": "Diaz",
		"birthdate": "1990-04-15", "updated_at": T0 - 3600,
		"email": "ana@yimall.co", "email_verified": true,
	});
	let get = w.userinfo(&token).await;
	assert_eq!(get.status, StatusCode::OK);
	assert_eq!(get.content_type(), "application/json");
	assert_eq!(get.json(), expected);
	assert_security_headers(&get);
	let post = w.form("/userinfo", &format!("bearer {token}"), &[]).await;
	assert_eq!(post.status, StatusCode::OK);
	assert_eq!(post.json(), expected);
	let body = w.form("/userinfo", "", &[("access_token", &token)]).await;
	assert_eq!(body.status, StatusCode::OK);
	assert_eq!(body.json(), expected);
}

/// FR-082 and RFC 6750, 3.1.
async fn userinfo_without_a_usable_bearer_presentation(w: World) {
	let token = w.access().await;
	let get = |uri: String, authorization: Option<&str>| {
		let mut request = Request::builder().uri(uri);
		if let Some(value) = authorization {
			request = request.header(header::AUTHORIZATION, value);
		}
		request.body(Body::empty()).unwrap()
	};
	for request in [
		get("/userinfo".to_owned(), None),
		get(format!("/userinfo?access_token={token}"), None),
		get("/userinfo".to_owned(), Some("Basic YTpi")),
	] {
		let answer = w.send(request).await;
		assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
		assert_eq!(answer.challenge(), "Bearer");
		assert_security_headers(&answer);
	}
	let bearer = format!("Bearer {token}");
	let twice = [("access_token", token.as_str()), ("access_token", "x")];
	for answer in [
		w.form("/userinfo", &bearer, &[("access_token", &token)])
			.await,
		w.form("/userinfo", "", &twice).await,
		w.send(get("/userinfo".to_owned(), Some("Bearer "))).await,
	] {
		assert_eq!(answer.status, StatusCode::BAD_REQUEST);
		assert_eq!(answer.challenge(), "Bearer error=\"invalid_request\"");
	}
}

/// FR-083: altered, expired, revoked, without the issuer in `aud`, not an
/// access token, of a client that is not active (FR-105, D-05) or of an
/// account that is not active.
async fn userinfo_refuses_an_unacceptable_token(w: World) {
	let refused = async |w: &World, token: &str| {
		let answer = w.userinfo(token).await;
		assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
		assert_eq!(answer.challenge(), "Bearer error=\"invalid_token\"");
		assert_security_headers(&answer);
	};
	let token = w.access().await;
	refused(&w, &tampered(&token)).await;
	refused(&w, "not-a-token").await;
	// Signed by the same keys, but it is not an access token.
	let id_token = w.issued(Spec::default()).await.id_token.unwrap();
	refused(&w, &id_token).await;
	let no_openid = w
		.token(Spec {
			scopes: "profile",
			..Spec::default()
		})
		.await;
	refused(&w, &no_openid).await;

	w.update("app-web", |c| c.state = ClientState::Suspended);
	refused(&w, &token).await;
	w.update("app-web", |c| c.state = ClientState::Revoked);
	refused(&w, &token).await;
	// Reactivated: what was issued before the suspension stays revoked.
	w.update("app-web", |c| {
		c.state = ClientState::Active;
		c.tokens_invalid_before = Some(at(0));
	});
	refused(&w, &token).await;
	w.update("app-web", |c| c.tokens_invalid_before = None);

	w.accounts.inactive.store(true, Ordering::SeqCst);
	refused(&w, &token).await;
	w.accounts.inactive.store(false, Ordering::SeqCst);

	assert_eq!(w.userinfo(&token).await.status, StatusCode::OK);
	w.clock.advance_secs(890);
	refused(&w, &token).await;
}

/// FR-084: the issuer in `aud` but no `openid`.
async fn userinfo_without_openid_is_insufficient_scope(w: World) {
	// Only a record can have the issuer in `aud` without `openid`.
	let jti = Jti::from_entropy([5; 16]);
	let token = w.token_without_openid(&jti).await;
	let answer = w.userinfo(&token).await;
	assert_eq!(answer.status, StatusCode::FORBIDDEN);
	assert_eq!(
		answer.challenge(),
		"Bearer error=\"insufficient_scope\", scope=\"openid\""
	);
}

/// FR-085: the `userinfo` part of `claims`; never the phone.
async fn userinfo_adds_the_requested_claims_and_never_the_phone(w: World) {
	let token = w
		.token(Spec {
			scopes: "openid",
			userinfo_claims: &["birthdate", "phone_number", "sub"],
			..Spec::default()
		})
		.await;
	let answer = w.userinfo(&token).await;
	assert_eq!(
		answer.json(),
		json!({"sub": SUB, "birthdate": "1990-04-15"})
	);
}

/// FR-086; `none` is answered as plain JSON.
async fn userinfo_is_signed_when_the_client_registered_an_algorithm(w: World) {
	let token = w.access().await;
	w.update("app-web", |c| c.userinfo_alg = Some(OptionalAlg::None));
	let plain = w.userinfo(&token).await;
	assert_eq!(plain.content_type(), "application/json");
	assert_eq!(plain.json()["sub"], SUB);

	w.update("app-web", |c| {
		c.userinfo_alg = Some(OptionalAlg::Signed(SigningAlg::Es256));
	});
	let answer = w.userinfo(&token).await;
	assert_eq!(answer.status, StatusCode::OK);
	assert_eq!(answer.content_type(), "application/jwt");
	let jwt = String::from_utf8(answer.body.clone()).unwrap();
	let jws = RustCryptoClientJose::new(Arc::new(OsEntropy))
		.verify(
			&jwt,
			&w.keys.published().await.unwrap(),
			&[SigningAlg::Es256],
		)
		.expect("signed by the issuer");
	let claims: Value = serde_json::from_slice(&jws.payload).unwrap();
	assert_eq!(claims["iss"], ISSUER);
	assert_eq!(claims["aud"], "app-web");
	assert_eq!(claims["sub"], SUB);
	assert_eq!(claims["email"], "ana@yimall.co");
}

/// FR-087, signed then encrypted, and encrypted only; without a usable key
/// nothing is delivered in clear.
async fn userinfo_is_encrypted_for_the_client(w: World) {
	let pair = RustCryptoKeyGenerator
		.generate(Algorithm::RsaOaep256)
		.await
		.unwrap();
	let mut jwk = pair.public_jwk.to_json();
	jwk["kid"] = "enc-1".into();
	let token = w.access().await;
	w.update("app-web", |c| {
		c.keys = ClientKeys::Inline(json!({"keys": [jwk.clone()]}));
		c.userinfo_alg = Some(OptionalAlg::Signed(SigningAlg::Rs256));
		c.userinfo_encryption = Some(Encryption {
			alg: KeyWrapAlg::RsaOaep256,
			enc: ContentEnc::A256Gcm,
		});
	});
	for signed in [true, false] {
		if !signed {
			w.update("app-web", |c| c.userinfo_alg = None);
		}
		let answer = w.userinfo(&token).await;
		assert_eq!(answer.content_type(), "application/jwt");
		let jwe = String::from_utf8(answer.body.clone()).unwrap();
		let (header, plain) = decrypt(&jwe, &pair.private_key);
		assert_eq!(header["alg"], "RSA-OAEP-256");
		assert_eq!(header["enc"], "A256GCM");
		if signed {
			assert_eq!(header["cty"], "JWT");
			assert_eq!(jwt_claims(std::str::from_utf8(&plain).unwrap())["sub"], SUB);
		} else {
			assert!(header.get("cty").is_none());
			let claims: Value = serde_json::from_slice(&plain).unwrap();
			assert_eq!(claims["sub"], SUB);
		}
	}
	w.update("app-web", |c| c.keys = ClientKeys::None);
	let answer = w.userinfo(&token).await;
	assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(!String::from_utf8_lossy(&answer.body).contains(SUB));
}

fn decrypt(jwe: &str, key: &PrivateKeyDer) -> (Value, Vec<u8>) {
	let parts: Vec<&str> = jwe.split('.').collect();
	assert_eq!(parts.len(), 5);
	let part = |i: usize| URL_SAFE_NO_PAD.decode(parts[i]).unwrap();
	let cek = RustCryptoJose
		.unwrap_cek(Algorithm::RsaOaep256, key, &part(1))
		.unwrap();
	let plain = RustCryptoJose
		.decrypt_content(
			ContentEncryption::A256Gcm,
			&cek,
			&part(2),
			parts[0].as_bytes(),
			&part(3),
			&part(4),
		)
		.unwrap();
	(serde_json::from_slice(&part(0)).unwrap(), plain)
}

// ---- Revocation -------------------------------------------------------------

/// FR-088: client authentication as at the token endpoint.
async fn revocation_authenticates_the_client(w: World) {
	let token = w.access().await;
	let answer = w
		.form("/revoke", &basic("app-web", "wrong"), &[("token", &token)])
		.await;
	assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
	assert_eq!(answer.json()["error"], "invalid_client");
	assert!(answer.challenge().starts_with("Basic"));
	assert!(w.active(&token).await);
	assert_eq!(
		w.backend.audit_types().await.last().unwrap(),
		"client_authentication_failed"
	);
	// A public client revokes its own with its `client_id`.
	let public = w
		.token(Spec {
			client: "app-pub",
			..Spec::default()
		})
		.await;
	let answer = w
		.form(
			"/revoke",
			"",
			&[("client_id", "app-pub"), ("token", &public)],
		)
		.await;
	assert_eq!(answer.status, StatusCode::OK);
	assert!(!w.active(&public).await);
}

/// FR-089, BR-021, FR-116: the family and its access tokens.
async fn revoking_a_refresh_token_revokes_the_family(w: World) {
	let refresh = w.family("f-1", "app-web", 1).await;
	let of_family = w
		.token(Spec {
			family: Some("f-1".to_owned()),
			..Spec::default()
		})
		.await;
	let other = w.access().await;
	let answer = w.revoke("app-web", &[("token", &refresh)]).await;
	assert_eq!(answer.status, StatusCode::OK);
	assert!(answer.body.is_empty());
	assert_security_headers(&answer);
	assert_eq!(
		w.family_revoked(&refresh).await,
		Some(RevocationCause::ClientRequest)
	);
	assert!(!w.active(&of_family).await);
	assert!(w.active(&other).await);
	let published = w.backend.published().await;
	assert_eq!(published.len(), 1);
	assert_eq!(published[0].0, "tokens_revoked_client_request");
	let jti = jwt_claims(&of_family)["jti"].clone();
	let tokens = published[0].1["tokens"].as_array().unwrap();
	assert!(tokens.contains(&json!({"type": "refresh_token", "id": "f-1"})));
	assert!(tokens.contains(&json!({"type": "access_token", "id": jti})));
	assert!(tokens.iter().any(|t| t["type"] == "id_token"));
}

/// FR-090, FR-091, D-11: the access token and its ID token; repeating,
/// unknown or expired values change nothing.
async fn revoking_an_access_token_revokes_only_it(w: World) {
	let refresh = w.family("f-1", "app-web", 1).await;
	let token = w
		.token(Spec {
			family: Some("f-1".to_owned()),
			..Spec::default()
		})
		.await;
	let expired = w.access().await;
	let answer = w.revoke("app-web", &[("token", &token)]).await;
	assert_eq!(answer.status, StatusCode::OK);
	assert_eq!(
		w.introspect("rs-api", &token).await.json(),
		json!({"active": false})
	);
	assert_eq!(w.family_revoked(&refresh).await, None);
	let published = w.backend.published().await;
	assert_eq!(published.len(), 1);
	assert_eq!(published[0].1["tokens"].as_array().unwrap().len(), 2);
	w.clock.advance_secs(3600);
	let unknown = RefreshTokenValue::from_entropy([77; 32]);
	for value in [
		token.as_str(),
		expired.as_str(),
		unknown.expose(),
		"garbage",
		"a.b.c",
	] {
		let answer = w.revoke("app-web", &[("token", value)]).await;
		assert_eq!(answer.status, StatusCode::OK);
	}
	// What a suspension revoked stays untouched after reactivation (D-05).
	let marked = w.access().await;
	w.update("app-web", |c| c.tokens_invalid_before = Some(at(3610)));
	for value in [marked.as_str(), refresh.as_str()] {
		let answer = w.revoke("app-web", &[("token", value)]).await;
		assert_eq!(answer.status, StatusCode::OK);
	}
	assert_eq!(w.family_revoked(&refresh).await, None);
	assert_eq!(w.backend.published().await.len(), 1);
}

/// FR-092: the tokens of another client stay.
async fn the_tokens_of_another_client_are_not_revoked(w: World) {
	let refresh = w.family("f-x", "app-otra", 2).await;
	let token = w
		.token(Spec {
			client: "app-otra",
			..Spec::default()
		})
		.await;
	for value in [token.as_str(), refresh.as_str()] {
		let answer = w.revoke("app-web", &[("token", value)]).await;
		assert_eq!(answer.status, StatusCode::BAD_REQUEST);
		assert_eq!(answer.json()["error"], "invalid_request");
	}
	assert!(w.active(&token).await);
	assert_eq!(w.family_revoked(&refresh).await, None);
}

/// FR-093: the hint only orders the search; a malformed request is refused.
async fn the_type_hint_never_hides_a_token(w: World) {
	for (seed, hint) in [(1, "refresh_token"), (2, "access_token"), (3, "other")] {
		let refresh = w.family(&format!("f-{seed}"), "app-web", seed).await;
		let answer = w
			.revoke("app-web", &[("token", &refresh), ("token_type_hint", hint)])
			.await;
		assert_eq!(answer.status, StatusCode::OK);
		assert!(w.family_revoked(&refresh).await.is_some(), "{hint}");
	}
	let token = w.access().await;
	let answer = w
		.revoke(
			"app-web",
			&[("token", &token), ("token_type_hint", "refresh_token")],
		)
		.await;
	assert_eq!(answer.status, StatusCode::OK);
	assert!(!w.active(&token).await);
	for pairs in [vec![], vec![("token", "a"), ("token", "b")]] {
		let answer = w.revoke("app-web", &pairs).await;
		assert_eq!(answer.status, StatusCode::BAD_REQUEST);
		assert_eq!(answer.json()["error"], "invalid_request");
	}
}

// ---- Introspection ----------------------------------------------------------

/// FR-094, FR-095.
async fn introspection_is_only_for_authenticated_resource_servers(w: World) {
	let token = w.access().await;
	let answer = w
		.form(
			"/introspect",
			&basic("rs-api", "wrong"),
			&[("token", &token)],
		)
		.await;
	assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
	assert_eq!(answer.json()["error"], "invalid_client");
	let not_allowed = [
		w.introspect("app-web", &token).await,
		// In the catalog but public: anyone could claim to be it.
		w.form(
			"/introspect",
			"",
			&[("client_id", "rs-public"), ("token", &token)],
		)
		.await,
	];
	for answer in not_allowed {
		assert_eq!(answer.status, StatusCode::FORBIDDEN);
		assert_eq!(answer.json()["error"], "unauthorized_client");
	}
	let missing = w.form("/introspect", &basic("rs-api", SECRET), &[]).await;
	assert_eq!(missing.status, StatusCode::BAD_REQUEST);
	assert_eq!(missing.json()["error"], "invalid_request");
}

/// FR-096.
async fn an_active_token_is_described_to_its_resource_server(w: World) {
	let token = w.access().await;
	let answer = w.introspect("rs-api", &token).await;
	assert_eq!(answer.status, StatusCode::OK);
	assert_security_headers(&answer);
	assert_eq!(
		answer.json(),
		json!({
			"active": true, "scope": "openid profile email", "client_id": "app-web",
			"sub": SUB, "aud": [API, ISSUER], "iss": ISSUER, "exp": T0 + 900, "iat": T0,
			"jti": jwt_claims(&token)["jti"], "token_type": "Bearer",
		})
	);
}

/// FR-097: nothing but `{"active": false}`.
async fn an_inactive_token_gives_no_reason(w: World) {
	let inactive = async |w: &World, rs: &str, value: &str| {
		let answer = w.introspect(rs, value).await;
		assert_eq!(answer.status, StatusCode::OK);
		assert_eq!(answer.json(), json!({"active": false}));
	};
	let token = w.access().await;
	let refresh = w.family("f-1", "app-web", 1).await;
	inactive(&w, "rs-api", "unknown").await;
	inactive(&w, "rs-api", &tampered(&token)).await;
	inactive(&w, "rs-api", &refresh).await;
	inactive(&w, "rs-billing", &token).await;
	w.update("app-web", |c| c.state = ClientState::Suspended);
	inactive(&w, "rs-api", &token).await;
	assert!(!w.active(&token).await);
	w.update("app-web", |c| c.state = ClientState::Revoked);
	inactive(&w, "rs-api", &token).await;
	w.update("app-web", |c| {
		c.state = ClientState::Active;
		c.tokens_invalid_before = Some(at(0));
	});
	inactive(&w, "rs-api", &token).await;
	w.update("app-web", |c| c.tokens_invalid_before = None);
	w.accounts.inactive.store(true, Ordering::SeqCst);
	inactive(&w, "rs-api", &token).await;
	assert!(!w.active(&token).await);
	w.accounts.inactive.store(false, Ordering::SeqCst);
	w.clock.advance_secs(890);
	inactive(&w, "rs-api", &token).await;
}

/// FR-137: no `aud` check for the contexts of the Identity Provider.
async fn a_context_introspects_any_audience(w: World) {
	let token = w
		.token(Spec {
			client: "app-otra",
			sub: None,
			scopes: "ssf.manage",
			..Spec::default()
		})
		.await;
	let found = w.introspection.internal(&token).await.unwrap().unwrap();
	assert_eq!(found.client_id.as_str(), "app-otra");
	assert_eq!(found.subject.as_str(), "app-otra");
	assert_eq!(found.scopes.to_string(), "ssf.manage");
	assert_eq!(found.audience, [API]);
	assert_eq!((found.acr, found.auth_time), (None, None));
	let user = w.access().await;
	let found = w.introspection.internal(&user).await.unwrap().unwrap();
	assert_eq!(found.acr, Some(Acr::Mfa));
	assert_eq!(found.auth_time, Some(at(-60)));
}

// ---- Dependencies and membership --------------------------------------------

/// FR-120, BR-027.
async fn without_a_dependency_nothing_is_validated_or_revoked(w: World) {
	let token = w.access().await;
	let refresh = w.family("f-1", "app-web", 1).await;
	let all = async |w: &World| {
		[
			w.userinfo(&token).await,
			w.introspect("rs-api", &token).await,
			w.revoke("app-web", &[("token", &token)]).await,
		]
	};
	let unavailable = |answer: &Answer| {
		assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
		assert_eq!(answer.json()["error"], "temporarily_unavailable");
	};
	w.clients.down.store(true, Ordering::SeqCst);
	for answer in all(&w).await {
		unavailable(&answer);
	}
	unavailable(&w.revoke("app-web", &[("token", &refresh)]).await);
	assert!(w.introspection.internal(&token).await.is_err());
	assert!(
		w.membership
			.clients_of(&Subject::parse(SUB).unwrap())
			.await
			.is_err()
	);
	w.clients.down.store(false, Ordering::SeqCst);
	w.keys.down.store(true, Ordering::SeqCst);
	for answer in all(&w).await {
		unavailable(&answer);
	}
	w.keys.down.store(false, Ordering::SeqCst);
	w.accounts.down.store(true, Ordering::SeqCst);
	unavailable(&w.userinfo(&token).await);
	unavailable(&w.introspect("rs-api", &token).await);
	w.accounts.down.store(false, Ordering::SeqCst);
	assert!(w.active(&token).await);
	assert_eq!(w.family_revoked(&refresh).await, None);
}

/// FR-141: access tokens or families, of active clients, without what a
/// suspension revoked (D-05).
async fn membership_lists_each_client_with_something_active(w: World) {
	assert!(w.membership_of(SUB).await.is_empty());
	w.access().await;
	w.access().await;
	w.family("f-1", "app-otra", 1).await;
	assert_eq!(w.membership_of(SUB).await, ["app-otra", "app-web"]);
	assert!(w.membership_of(OTHER_SUB).await.is_empty());
	w.update("app-otra", |c| c.tokens_invalid_before = Some(at(0)));
	assert_eq!(w.membership_of(SUB).await, ["app-web"]);
	w.update("app-web", |c| c.state = ClientState::Suspended);
	assert!(w.membership_of(SUB).await.is_empty());
	w.update("app-web", |c| c.state = ClientState::Active);
	// The access tokens expire; the family of `app-otra` still counts.
	w.update("app-otra", |c| c.tokens_invalid_before = None);
	w.clock.advance_secs(900);
	assert_eq!(w.membership_of(SUB).await, ["app-otra"]);
	// Past the first page of the query: a client on the second one counts.
	for seed in 100..=200 {
		let client = if seed == 200 { "app-web" } else { "app-otra" };
		w.family(&format!("p-{seed}"), client, seed).await;
	}
	assert_eq!(w.membership_of(SUB).await, ["app-otra", "app-web"]);
}

macro_rules! contract_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					super::$name(world(Backend::memory()).await).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = Backend::postgres(stringify!($name)).await else {
						return;
					};
					super::$name(world(backend).await).await;
				}
			)+
		}
	};
}

contract_tests!(
	userinfo_takes_the_token_in_the_header_or_in_the_body,
	userinfo_without_a_usable_bearer_presentation,
	userinfo_refuses_an_unacceptable_token,
	userinfo_without_openid_is_insufficient_scope,
	userinfo_adds_the_requested_claims_and_never_the_phone,
	userinfo_is_signed_when_the_client_registered_an_algorithm,
	userinfo_is_encrypted_for_the_client,
	revocation_authenticates_the_client,
	revoking_a_refresh_token_revokes_the_family,
	revoking_an_access_token_revokes_only_it,
	the_tokens_of_another_client_are_not_revoked,
	the_type_hint_never_hides_a_token,
	introspection_is_only_for_authenticated_resource_servers,
	an_active_token_is_described_to_its_resource_server,
	an_inactive_token_gives_no_reason,
	a_context_introspects_any_audience,
	without_a_dependency_nothing_is_validated_or_revoked,
	membership_lists_each_client_with_something_active,
);
