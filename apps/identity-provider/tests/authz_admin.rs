//! Administration API of tokens (US-020: FR-110 to FR-114, FR-118, FR-124,
//! FR-130) with the real signer of `key-management`, the real administrator
//! check of `identity-and-accounts` and the in-memory and PostgreSQL storage
//! (the latter only with `TEST_DATABASE_URL`, also read from `.env.local`;
//! each test in its own temporary schema).

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http_body_util::BodyExt;
use identity_provider::app::{KeyManagement, KeyManagementAdapters};
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::*;
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::acl::{
	IdentityAdministrators, KeyManagementIssuerKeys, KeyManagementSigner,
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
use identity_provider::client_registry::application::ports::{
	AdminAuthError, AdminAuthenticator, JwksFetcher,
};
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::client_registry::infrastructure::admin_auth::StaticTokenAdminAuthenticator;
use identity_provider::client_registry::infrastructure::authorization_acl::AccessTokenAdminAuthenticator;
use identity_provider::identity_and_accounts::application::CheckAdministrator;
use identity_provider::identity_and_accounts::application::ports::AdministratorQuery;
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountState as IdentityState, AdminRole, AdministratorStanding,
};
use identity_provider::key_management::application::PublishedJwks;
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::{DomainError, Timestamp};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::{Value, json};
use tower::ServiceExt;

const T0: i64 = 1_800_000_000;
const ISSUER: &str = "https://idp.yimall.co";
const API: &str = "https://api.yimall.co";
const ADMIN: &str = "a0000000-0000-4000-8000-000000000001";
const U1: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const U2: &str = "1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed";
const U9: &str = "9b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed";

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

	async fn verify_secret(&self, _: &str, _: &str) -> Result<bool, DomainError> {
		Ok(false)
	}
}

#[derive(Default)]
struct Accounts {
	inactive: Mutex<BTreeSet<String>>,
}

#[async_trait]
impl AccountDirectory for Accounts {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
		let status = if self.inactive.lock().unwrap().contains(sub.as_str()) {
			AccountStatus::Inactive(AccountState::Deactivated)
		} else {
			AccountStatus::Active
		};
		Ok(Some(Account {
			sub: sub.clone(),
			status,
			claims: profile(),
		}))
	}
}

fn profile() -> ProfileClaims {
	ProfileClaims {
		email: "ana@yimall.co".to_owned(),
		email_verified: true,
		name: "Ana Diaz".to_owned(),
		given_name: "Ana".to_owned(),
		family_name: "Diaz".to_owned(),
		birthdate: "1990-04-15".to_owned(),
		preferred_username: None,
		updated_at: Timestamp::from_epoch_secs(T0 - 3600),
	}
}

/// The roles of `identity-and-accounts`.
#[derive(Default)]
struct Roles {
	admins: Mutex<HashMap<String, AdministratorStanding>>,
	down: AtomicBool,
}

#[async_trait]
impl AdministratorQuery for Roles {
	async fn standing_by_sub(
		&self,
		sub: &AccountId,
	) -> Result<Option<AdministratorStanding>, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("identity down"));
		}
		Ok(self.admins.lock().unwrap().get(sub.as_str()).copied())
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
		Some(Self {
			uow: Arc::new(PostgresUnitOfWork::new(schema.pool.clone())),
			tokens: Arc::new(PostgresQueries::new(schema.pool.clone())),
			outbox: Arc::new(PostgresOutboxStore::new(schema.pool.clone())),
			probe: Probe::Postgres(schema),
		})
	}

	/// Types of the administrator operations recorded.
	async fn admin_events(&self) -> Vec<String> {
		let all: Vec<String> = match &self.probe {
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
				.map(|row| row.try_get("", "event_type").unwrap())
				.collect(),
		};
		all.into_iter()
			.filter(|kind| kind.starts_with("admin_"))
			.collect()
	}

	async fn published(&self) -> Vec<(String, Value)> {
		self.outbox
			.pending()
			.await
			.unwrap()
			.into_iter()
			.map(|m| (m.message.event_type, m.message.payload))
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
				max_size: 8,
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
	roles: Arc<Roles>,
	clock: Arc<ManualClock>,
	issuer: Arc<TokenIssuer>,
	introspection: Arc<Introspection>,
	router: Router,
	seed: AtomicU32,
}

async fn world(backend: Backend) -> World {
	let master = STANDARD.encode([7_u8; 32]);
	let config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone())
	});
	let adapters = KeyManagementAdapters::in_memory(&config);
	let queries = adapters.queries.clone();
	let km = KeyManagement::start(adapters).await.unwrap();
	let keys = Arc::new(KeyManagementIssuerKeys::new(Arc::new(PublishedJwks::new(
		queries,
	))));
	let signer = Arc::new(KeyManagementSigner::new(km.signer.clone()));
	let clients = Arc::new(Clients::default());
	clients
		.all
		.lock()
		.unwrap()
		.extend(["app-web", "app-otra", "console"].map(client));
	let accounts = Arc::new(Accounts::default());
	let roles = Arc::new(Roles::default());
	roles.admins.lock().unwrap().insert(
		ADMIN.to_owned(),
		AdministratorStanding {
			state: IdentityState::Active,
			role: AdminRole::Granted,
		},
	);
	let clock = Arc::new(ManualClock::new(at(10)));
	let entropy = Arc::new(OsEntropy);
	let jose = Arc::new(RustCryptoClientJose::new(entropy.clone()));
	let crypto = ClientCrypto::new(
		jose.clone(),
		Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
	);
	let issuer = Arc::new(TokenIssuer::new(signer, crypto, entropy, ISSUER.to_owned()));
	let inspector = Arc::new(AccessTokenInspector::new(AccessTokenInspectorPorts {
		jose,
		keys,
		tokens: backend.tokens.clone(),
		clients: clients.clone(),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
	}));
	let introspection = Arc::new(Introspection::new(IntrospectionPorts {
		inspector,
		accounts: accounts.clone(),
	}));
	let administration = Arc::new(TokenAdministration::new(TokenAdministrationPorts {
		introspection: introspection.clone(),
		administrators: Arc::new(IdentityAdministrators::new(CheckAdministrator::new(
			roles.clone(),
		))),
		clients: clients.clone(),
		tokens: backend.tokens.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
	}));
	let router = build_admin_tokens_router(AdminTokensHttpState::new(administration));
	World {
		backend,
		clients,
		accounts,
		roles,
		clock,
		issuer,
		introspection,
		router,
		seed: AtomicU32::new(1),
	}
}

struct Spec {
	client: &'static str,
	sub: Option<&'static str>,
	scopes: &'static str,
	acr: Acr,
}

impl Default for Spec {
	fn default() -> Self {
		Self {
			client: "app-web",
			sub: Some(U1),
			scopes: "openid profile",
			acr: Acr::Mfa,
		}
	}
}

fn authentication(sub: &str, acr: Acr) -> UserAuthentication {
	UserAuthentication {
		sub: Subject::parse(sub).unwrap(),
		auth_time: at(-60),
		acr,
		amr: Amr::new(vec!["pwd".into()]).unwrap(),
		sid: SessionId::parse("s-1").unwrap(),
	}
}

fn resources() -> ResourceSet {
	ResourceSet::new([ResourceUri::parse(API).unwrap()]).unwrap()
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

	fn assert_error(&self, status: StatusCode, error: &str) {
		assert_eq!(self.status, status, "{error}");
		assert_eq!(self.json()["error"], error);
		assert!(self.json()["error_description"].is_string());
	}
}

impl World {
	fn update(&self, id: &str, change: impl Fn(&mut RegisteredClient)) {
		for client in self.clients.all.lock().unwrap().iter_mut() {
			if client.client_id.as_str() == id {
				change(client);
			}
		}
	}

	/// A recorded and signed access token, issued at `at(0)`.
	async fn token(&self, spec: Spec) -> String {
		let client = self.clients.find(spec.client).await.unwrap().unwrap();
		let scopes = ScopeSet::parse(spec.scopes).unwrap();
		let claims = RequestedClaims::default();
		let resources = resources();
		let authentication = spec.sub.map(|sub| authentication(sub, spec.acr));
		let profile = profile();
		let origin = match spec.sub {
			Some(_) => AccessTokenOrigin::AuthorizationCode {
				code: AuthorizationCodeValue::from_entropy([9; 32]).hash(),
				family: None,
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
		issued.access_token
	}

	async fn admin(&self) -> String {
		self.token(Spec {
			client: "console",
			sub: Some(ADMIN),
			..Spec::default()
		})
		.await
	}

	/// A family of `client` and `sub`; returns its identifier and token.
	async fn family(&self, client: &str, sub: &str) -> (String, String) {
		let number = self.seed.fetch_add(1, Ordering::SeqCst);
		let mut seed = [0_u8; 32];
		seed[..4].copy_from_slice(&number.to_be_bytes());
		let id = format!("family-{number:04}");
		let value = RefreshTokenValue::from_entropy(seed);
		let family = RefreshFamily::start(
			NewRefreshFamily {
				id: FamilyId::parse(&id).unwrap(),
				client_id: client_id(client),
				scopes: ScopeSet::parse("openid offline_access").unwrap(),
				resources: resources(),
				claims: RequestedClaims::default(),
				authentication: authentication(sub, Acr::Pwd),
				code: AuthorizationCodeValue::from_entropy(seed).hash(),
				token: value.hash(),
			},
			at(0),
		);
		let mut tx = self.backend.uow.begin().await.unwrap();
		tx.refresh_families().insert(&family).await.unwrap();
		tx.commit().await.unwrap();
		(id, value.expose().to_owned())
	}

	async fn family_cause(&self, token: &str) -> Option<RevocationCause> {
		let hash = RefreshTokenValue::parse(token).unwrap().hash();
		let family = self.backend.tokens.family_of_token(&hash).await.unwrap();
		family.unwrap().data().revocation.map(|r| r.cause)
	}

	async fn active(&self, token: &str) -> bool {
		self.introspection.internal(token).await.unwrap().is_some()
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

	async fn post(&self, token: Option<&str>, content_type: &str, body: &str) -> Answer {
		let mut request = Request::builder()
			.method(Method::POST)
			.uri("/admin/tokens/revoke")
			.header(header::CONTENT_TYPE, content_type);
		if let Some(token) = token {
			request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
		}
		self.send(request.body(Body::from(body.to_owned())).unwrap())
			.await
	}

	async fn revoke(&self, token: &str, body: Value) -> Answer {
		self.post(Some(token), "application/json", &body.to_string())
			.await
	}

	async fn list(&self, token: Option<&str>, query: &str) -> Answer {
		let mut request = Request::builder().uri(format!("/admin/tokens?{query}"));
		if let Some(token) = token {
			request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
		}
		self.send(request.body(Body::empty()).unwrap()).await
	}

	/// The identifiers of every page of a query.
	async fn pages(&self, token: &str, query: &str) -> Vec<Vec<String>> {
		let mut pages = Vec::new();
		let mut page = Some(1);
		while let Some(number) = page {
			let answer = self
				.list(Some(token), &format!("{query}&page={number}"))
				.await;
			assert_eq!(answer.status, StatusCode::OK);
			let body = answer.json();
			assert_eq!(body["page"], number);
			pages.push(
				body["tokens"]
					.as_array()
					.unwrap()
					.iter()
					.map(|t| t["id"].as_str().unwrap().to_owned())
					.collect(),
			);
			page = body["next_page"].as_u64();
		}
		pages
	}
}

fn assert_security_headers(answer: &Answer) {
	assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(answer.headers["x-content-type-options"], "nosniff");
	assert!(answer.headers.contains_key("strict-transport-security"));
	assert!(answer.headers.contains_key("content-security-policy"));
}

// ---- Revocation -------------------------------------------------------------

/// FR-110, FR-118, FR-116, FR-139: access tokens and families are counted, the
/// ID tokens issued along are not.
async fn revoking_a_client_revokes_and_counts_its_tokens(w: World) {
	let admin = w.admin().await;
	let mut access = Vec::new();
	for index in 0..30 {
		let sub = if index % 2 == 0 { U1 } else { U2 };
		access.push(
			w.token(Spec {
				sub: Some(sub),
				..Spec::default()
			})
			.await,
		);
	}
	let mut families = Vec::new();
	for _ in 0..12 {
		families.push(w.family("app-web", U1).await.1);
	}
	let (_, other) = w.family("app-otra", U1).await;

	let answer = w.revoke(&admin, json!({"client_id": "app-web"})).await;
	assert_eq!(answer.status, StatusCode::OK);
	assert_eq!(answer.json(), json!({"revoked": 42}));
	assert_security_headers(&answer);

	for token in &access {
		assert!(!w.active(token).await);
	}
	for token in &families {
		assert_eq!(
			w.family_cause(token).await,
			Some(RevocationCause::Administrator)
		);
	}
	assert_eq!(w.family_cause(&other).await, None);
	assert!(w.active(&admin).await);
	assert_eq!(w.backend.admin_events().await, ["admin_tokens_revoked"]);
	let published = w.backend.published().await;
	let subjects: BTreeSet<&str> = published
		.iter()
		.map(|(kind, payload)| {
			assert_eq!(kind, "tokens_revoked_administrator");
			assert_eq!(payload["client_ids"], json!(["app-web"]));
			assert_eq!(payload["ip"], "203.0.113.10");
			payload["sub"].as_str().unwrap()
		})
		.collect();
	assert_eq!(subjects, BTreeSet::from([U1, U2]));
}

/// FR-111.
async fn revoking_a_user_reaches_every_client(w: World) {
	let admin = w.admin().await;
	let mut access = Vec::new();
	for client in ["app-web", "app-web", "app-web", "app-otra", "app-otra"] {
		access.push(
			w.token(Spec {
				client,
				..Spec::default()
			})
			.await,
		);
	}
	let (_, family) = w.family("app-web", U1).await;
	let others = w
		.token(Spec {
			sub: Some(U2),
			..Spec::default()
		})
		.await;

	let answer = w.revoke(&admin, json!({"sub": U1})).await;
	assert_eq!(answer.json(), json!({"revoked": 6}));
	for token in &access {
		assert!(!w.active(token).await);
	}
	assert!(w.family_cause(&family).await.is_some());
	assert!(w.active(&others).await);

	// Repeating it, or a user without tokens, revokes nothing and is audited.
	for sub in [U1, U9] {
		let answer = w.revoke(&admin, json!({"sub": sub})).await;
		assert_eq!(answer.status, StatusCode::OK);
		assert_eq!(answer.json(), json!({"revoked": 0}));
	}
	assert_eq!(w.backend.admin_events().await.len(), 3);
}

// ---- Queries ----------------------------------------------------------------

/// FR-112, FR-118, NFR-004.
async fn active_tokens_are_described_without_value_or_hash(w: World) {
	let admin = w.admin().await;
	let access = w.token(Spec::default()).await;
	let (family, refresh) = w.family("app-web", U1).await;
	for query in ["client_id=app-web".to_owned(), format!("sub={U1}")] {
		let answer = w.list(Some(&admin), &query).await;
		assert_eq!(answer.status, StatusCode::OK);
		assert_security_headers(&answer);
		let body = answer.json();
		assert_eq!(body["page"], 1);
		assert_eq!(body["next_page"], Value::Null);
		let tokens = body["tokens"].as_array().unwrap();
		assert_eq!(tokens.len(), 2);
		for token in tokens {
			let fields: BTreeSet<&str> = token
				.as_object()
				.unwrap()
				.keys()
				.map(String::as_str)
				.collect();
			assert_eq!(
				fields,
				BTreeSet::from([
					"aud",
					"client_id",
					"expires_at",
					"id",
					"issued_at",
					"scope",
					"sub",
					"type"
				])
			);
			assert_eq!(token["client_id"], "app-web");
			assert_eq!(token["sub"], U1);
			assert_eq!(token["issued_at"], T0);
		}
		let refresh_entry = tokens.iter().find(|t| t["id"] == family).unwrap();
		assert_eq!(refresh_entry["type"], "refresh_token");
		assert_eq!(refresh_entry["scope"], "openid offline_access");
		assert_eq!(refresh_entry["aud"], json!([API]));
		let access_entry = tokens.iter().find(|t| t["id"] != family).unwrap();
		assert_eq!(access_entry["type"], "access_token");
		assert_eq!(access_entry["aud"], json!([API, ISSUER]));
		assert_eq!(access_entry["expires_at"], T0 + 900);
		let text = String::from_utf8(answer.body.clone()).unwrap();
		assert!(!text.contains(&access));
		assert!(!text.contains(&refresh));
		assert!(!text.contains(RefreshTokenValue::parse(&refresh).unwrap().hash().as_str()));
	}
	assert_eq!(
		w.backend.admin_events().await,
		["admin_tokens_queried", "admin_tokens_queried"]
	);
}

/// FR-124, BR-028.
async fn the_query_is_paged_by_one_hundred(w: World) {
	let admin = w.admin().await;
	for _ in 0..250 {
		w.family("app-web", U1).await;
	}
	for query in ["client_id=app-web".to_owned(), format!("sub={U1}")] {
		let pages = w.pages(&admin, &query).await;
		assert_eq!(
			pages.iter().map(Vec::len).collect::<Vec<_>>(),
			[100, 100, 50]
		);
		let distinct: BTreeSet<&String> = pages.iter().flatten().collect();
		assert_eq!(distinct.len(), 250);
	}
	let beyond = w
		.list(Some(&admin), "client_id=app-web&page=4")
		.await
		.json();
	assert_eq!(beyond["tokens"], json!([]));
	assert_eq!(beyond["next_page"], Value::Null);
}

/// FR-097, decision D-05: what a suspension or a revocation of the client
/// already ended is not listed as active.
async fn tokens_of_a_client_that_lost_access_are_not_listed(w: World) {
	let admin = w.admin().await;
	w.token(Spec::default()).await;
	let (kept, _) = w.family("app-otra", U1).await;
	let by_sub = format!("sub={U1}");

	w.update("app-web", |c| c.tokens_invalid_before = Some(at(0)));
	assert_eq!(w.pages(&admin, &by_sub).await, [vec![kept.clone()]]);
	assert_eq!(
		w.pages(&admin, "client_id=app-web").await,
		[Vec::<String>::new()]
	);

	w.update("app-web", |c| {
		c.tokens_invalid_before = None;
		c.state = ClientState::Revoked;
	});
	assert_eq!(w.pages(&admin, &by_sub).await, [vec![kept]]);
	assert_eq!(
		w.pages(&admin, "client_id=app-web").await,
		[Vec::<String>::new()]
	);
}

// ---- Rejections -------------------------------------------------------------

/// FR-113.
async fn an_unknown_client_is_not_found(w: World) {
	let admin = w.admin().await;
	w.revoke(&admin, json!({"client_id": "app-fantasma"}))
		.await
		.assert_error(StatusCode::NOT_FOUND, "not_found");
	w.list(Some(&admin), "client_id=app-fantasma")
		.await
		.assert_error(StatusCode::NOT_FOUND, "not_found");
	assert!(w.backend.admin_events().await.is_empty());
}

/// FR-114: nothing is executed. Only an access token of this server, alive
/// and directed to it, authenticates.
async fn requests_without_a_usable_token_are_unauthenticated(w: World) {
	let victim = w.token(Spec::default()).await;
	let admin = w.admin().await;
	// Without `openid` the issuer is not in `aud`.
	let directed_elsewhere = w
		.token(Spec {
			client: "console",
			sub: Some(ADMIN),
			scopes: "profile",
			..Spec::default()
		})
		.await;
	let tampered = format!("{}x", admin);
	let body = json!({"client_id": "app-web"}).to_string();
	for token in [
		None,
		Some("static-admin-token"),
		Some(tampered.as_str()),
		Some(directed_elsewhere.as_str()),
	] {
		let answer = w.post(token, "application/json", &body).await;
		answer.assert_error(StatusCode::UNAUTHORIZED, "unauthenticated");
		assert_eq!(answer.challenge(), "Bearer");
		w.list(token, "client_id=app-web")
			.await
			.assert_error(StatusCode::UNAUTHORIZED, "unauthenticated");
	}
	// The caller comes before the form of the request.
	w.post(None, "text/plain", "nonsense")
		.await
		.assert_error(StatusCode::UNAUTHORIZED, "unauthenticated");
	// Expired.
	w.clock.advance_secs(891);
	w.post(Some(&admin), "application/json", &body)
		.await
		.assert_error(StatusCode::UNAUTHORIZED, "unauthenticated");
	w.clock.advance_secs(-891);
	// Account no longer active.
	w.accounts.inactive.lock().unwrap().insert(ADMIN.to_owned());
	w.post(Some(&admin), "application/json", &body)
		.await
		.assert_error(StatusCode::UNAUTHORIZED, "unauthenticated");
	w.accounts.inactive.lock().unwrap().clear();
	assert!(w.active(&victim).await);
	assert!(w.backend.admin_events().await.is_empty());
}

/// FR-114, FR-130.
async fn only_an_administrator_with_mfa_operates(w: World) {
	let victim = w.token(Spec::default()).await;
	let body = json!({"client_id": "app-web"});
	for spec in [
		Spec::default(),
		Spec {
			acr: Acr::Pwd,
			..Spec::default()
		},
		// A client on its own is nobody's account.
		Spec {
			sub: None,
			..Spec::default()
		},
	] {
		let person = w.token(spec).await;
		w.revoke(&person, body.clone())
			.await
			.assert_error(StatusCode::FORBIDDEN, "forbidden");
		w.list(Some(&person), "client_id=app-web")
			.await
			.assert_error(StatusCode::FORBIDDEN, "forbidden");
	}
	let password_only = w
		.token(Spec {
			client: "console",
			sub: Some(ADMIN),
			acr: Acr::Pwd,
			..Spec::default()
		})
		.await;
	let answer = w.revoke(&password_only, body.clone()).await;
	answer.assert_error(StatusCode::UNAUTHORIZED, "insufficient_user_authentication");
	assert_eq!(
		answer.challenge(),
		"Bearer error=\"insufficient_user_authentication\", acr_values=\"mfa\""
	);
	// The role is looked at on every request.
	let admin = w.admin().await;
	w.roles.admins.lock().unwrap().clear();
	w.revoke(&admin, body)
		.await
		.assert_error(StatusCode::FORBIDDEN, "forbidden");
	assert!(w.active(&victim).await);
	assert!(w.backend.admin_events().await.is_empty());
}

/// FR-114.
async fn a_malformed_request_is_invalid(w: World) {
	let victim = w.token(Spec::default()).await;
	let admin = w.admin().await;
	for body in [
		"",
		"nonsense",
		"[]",
		"{}",
		r#"{"client_id":""}"#,
		r#"{"client_id":7}"#,
		r#"{"client_id":"app web"}"#,
		r#"{"sub":"u-1"}"#,
		r#"{"client_id":"app-web","client_id":"app-otra"}"#,
		r#"{"client_id":"app-web","other":1}"#,
		&format!(r#"{{"client_id":"app-web","sub":"{U1}"}}"#),
	] {
		w.post(Some(&admin), "application/json", body)
			.await
			.assert_error(StatusCode::BAD_REQUEST, "invalid_request");
	}
	w.post(
		Some(&admin),
		"application/x-www-form-urlencoded",
		"client_id=app-web",
	)
	.await
	.assert_error(StatusCode::BAD_REQUEST, "invalid_request");
	for query in [
		"",
		"page=1",
		"client_id=",
		"sub=u-1",
		"client_id=app-web&client_id=app-otra",
		"client_id=app-web&other=1",
		"client_id=app-web&page=0",
		"client_id=app-web&page=x",
		&format!("client_id=app-web&sub={U1}"),
	] {
		w.list(Some(&admin), query)
			.await
			.assert_error(StatusCode::BAD_REQUEST, "invalid_request");
	}
	assert!(w.active(&victim).await);
	assert!(w.backend.admin_events().await.is_empty());
}

/// FR-070 and FR-096 of `client-registry`: its administration API accepts the
/// static token and the access token of an active administrator with `mfa`.
async fn the_client_registry_recognises_the_administrator(w: World) {
	let static_token = "token-de-administracion-0123456789";
	let authenticator = AccessTokenAdminAuthenticator::new(
		Arc::new(StaticTokenAdminAuthenticator::new(Some(static_token))),
		AdministratorAuthentication::new(
			w.introspection.clone(),
			Arc::new(IdentityAdministrators::new(CheckAdministrator::new(
				w.roles.clone(),
			))),
		),
	);
	let check = async |token: &str| {
		authenticator
			.authenticate(Some(&format!("Bearer {token}")))
			.await
	};
	let admin = w.admin().await;
	assert_eq!(check(&admin).await, Ok(()));
	assert_eq!(check(static_token).await, Ok(()));

	let password_only = w
		.token(Spec {
			client: "console",
			sub: Some(ADMIN),
			acr: Acr::Pwd,
			..Spec::default()
		})
		.await;
	assert_eq!(
		check(&password_only).await,
		Err(AdminAuthError::InsufficientUserAuthentication)
	);
	let person = w.token(Spec::default()).await;
	assert_eq!(check(&person).await, Err(AdminAuthError::Forbidden));
	let client = w
		.token(Spec {
			sub: None,
			..Spec::default()
		})
		.await;
	assert_eq!(check(&client).await, Err(AdminAuthError::Forbidden));
	// Not directed to the issuer: handed to a resource server.
	let elsewhere = w
		.token(Spec {
			client: "console",
			sub: Some(ADMIN),
			scopes: "profile",
			..Spec::default()
		})
		.await;
	assert_eq!(
		check(&elsewhere).await,
		Err(AdminAuthError::Unauthenticated)
	);
	assert_eq!(check("nada").await, Err(AdminAuthError::Unauthenticated));
	assert_eq!(
		authenticator.authenticate(None).await,
		Err(AdminAuthError::Unauthenticated)
	);

	// Without its dependency nobody gets in, except with the static token.
	w.roles.down.store(true, Ordering::SeqCst);
	assert_eq!(check(&admin).await, Err(AdminAuthError::Unavailable));
	assert_eq!(check(static_token).await, Ok(()));
	w.roles.down.store(false, Ordering::SeqCst);

	// Role, state and expiry are looked at on every request.
	w.roles.admins.lock().unwrap().insert(
		ADMIN.to_owned(),
		AdministratorStanding {
			state: IdentityState::Deactivated,
			role: AdminRole::Granted,
		},
	);
	assert_eq!(check(&admin).await, Err(AdminAuthError::Forbidden));
}

/// FR-120, BR-027.
async fn without_a_dependency_nothing_is_done(w: World) {
	let victim = w.token(Spec::default()).await;
	let admin = w.admin().await;
	for down in [&w.roles.down, &w.clients.down] {
		down.store(true, Ordering::SeqCst);
		w.revoke(&admin, json!({"client_id": "app-web"}))
			.await
			.assert_error(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable");
		w.list(Some(&admin), "client_id=app-web")
			.await
			.assert_error(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable");
		down.store(false, Ordering::SeqCst);
	}
	assert!(w.active(&victim).await);
	assert!(w.backend.admin_events().await.is_empty());
}

macro_rules! suite {
	($($name:ident),+ $(,)?) => {
		mod memory {
			$(#[tokio::test]
			async fn $name() {
				super::$name(super::world(super::Backend::memory()).await).await;
			})+
		}
		mod postgres {
			$(#[tokio::test(flavor = "multi_thread")]
			async fn $name() {
				if let Some(backend) = super::Backend::postgres(stringify!($name)).await {
					super::$name(super::world(backend).await).await;
				}
			})+
		}
	};
}

suite!(
	revoking_a_client_revokes_and_counts_its_tokens,
	revoking_a_user_reaches_every_client,
	active_tokens_are_described_without_value_or_hash,
	the_query_is_paged_by_one_hundred,
	tokens_of_a_client_that_lost_access_are_not_listed,
	an_unknown_client_is_not_found,
	requests_without_a_usable_token_are_unauthenticated,
	only_an_administrator_with_mfa_operates,
	a_malformed_request_is_invalid,
	without_a_dependency_nothing_is_done,
	the_client_registry_recognises_the_administrator,
);
