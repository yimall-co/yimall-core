//! The `refresh_token` and `client_credentials` grants (US-010, US-011): the
//! real signer of `key-management` and the in-memory and PostgreSQL storage
//! (the latter only with `TEST_DATABASE_URL`, also read from `.env.local`; each
//! test in its own temporary schema).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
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
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::key_management::application::PublishedJwks;
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::{DomainError, Timestamp};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::{Value, json};
use tokio::sync::Barrier;

const T0: i64 = 1_800_000_000;
const AUTH_TIME: i64 = T0 - 60;
const ISSUER: &str = "https://idp.yimall.co";
const CB: &str = "https://app.yimall.co/callback";
const API: &str = "https://api.yimall.co";
const BILLING: &str = "https://billing.yimall.co";
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

// ---- Dependencies -----------------------------------------------------------

struct Clients(Mutex<Vec<RegisteredClient>>);

#[async_trait]
impl ClientDirectory for Clients {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		Ok(self
			.0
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
	inactive: AtomicBool,
}

#[async_trait]
impl AccountDirectory for Accounts {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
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
				name: String::new(),
				given_name: "Ana".to_owned(),
				family_name: "Diaz".to_owned(),
				birthdate: "1990-05-17".to_owned(),
				preferred_username: None,
				updated_at: Timestamp::from_epoch_secs(T0 - 3600),
			},
		}))
	}
}

/// The signer of `key-management`, which the test can turn off.
struct Signer {
	real: KeyManagementSigner,
	broken: AtomicBool,
	/// Held by a test to stop an issuance in the middle of its transaction.
	hold: Arc<tokio::sync::Mutex<()>>,
	entered: tokio::sync::Notify,
}

#[async_trait]
impl TokenSigner for Signer {
	async fn sign(
		&self,
		alg: SigningAlg,
		typ: Option<&str>,
		claims: &[u8],
	) -> Result<String, DomainError> {
		self.entered.notify_one();
		let _open = self.hold.lock().await;
		if self.broken.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("no key"));
		}
		self.real.sign(alg, typ, claims).await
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
	codes: Arc<dyn CodeQueries>,
	outbox: Arc<dyn OutboxStore>,
	probe: Probe,
}

impl Backend {
	fn memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			uow: Arc::new(store.clone()),
			tokens: Arc::new(store.clone()),
			codes: Arc::new(store.clone()),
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
			tokens: Arc::new(queries.clone()),
			codes: Arc::new(queries),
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
		redirect_uris: vec![CB.to_owned()],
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

/// A code as `authorization` stores it, issued at `T0`.
struct Code {
	value: AuthorizationCodeValue,
	scopes: &'static str,
	resources: &'static [&'static str],
	nonce: Option<&'static str>,
	id_token_claims: &'static [&'static str],
}

impl Code {
	fn new(seed: u8) -> Self {
		Self {
			value: AuthorizationCodeValue::from_entropy([seed; 32]),
			scopes: "openid profile offline_access",
			resources: &[API],
			nonce: Some("n-1"),
			id_token_claims: &[],
		}
	}
}

struct World {
	backend: Backend,
	exchange: Arc<CodeExchange>,
	refresh: Arc<RefreshGrant>,
	machine: Arc<ClientCredentialsGrant>,
	clients: Arc<Clients>,
	accounts: Arc<Accounts>,
	signer: Arc<Signer>,
	clock: Arc<ManualClock>,
	keys: JwkSet,
}

async fn world(backend: Backend) -> World {
	let master = STANDARD.encode([7_u8; 32]);
	let config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone())
	});
	let adapters = KeyManagementAdapters::in_memory(&config);
	let queries = adapters.queries.clone();
	let km = KeyManagement::start(adapters).await.unwrap();
	let keys = KeyManagementIssuerKeys::new(Arc::new(PublishedJwks::new(queries)))
		.published()
		.await
		.unwrap();
	let signer = Arc::new(Signer {
		real: KeyManagementSigner::new(km.signer.clone()),
		broken: AtomicBool::new(false),
		hold: Arc::default(),
		entered: tokio::sync::Notify::new(),
	});
	let clients = Arc::new(Clients(Mutex::new(vec![
		client("app-web"),
		client("app-otra"),
	])));
	let accounts = Arc::new(Accounts::default());
	let clock = Arc::new(ManualClock::new(at(10)));
	let entropy = Arc::new(OsEntropy);
	let crypto = ClientCrypto::new(
		Arc::new(RustCryptoClientJose::new(entropy.clone())),
		Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
	);
	let issuer = Arc::new(TokenIssuer::new(
		signer.clone(),
		crypto,
		entropy.clone(),
		ISSUER.to_owned(),
	));
	let exchange = Arc::new(CodeExchange::new(CodeExchangePorts {
		clients: clients.clone(),
		accounts: accounts.clone(),
		codes: backend.codes.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
		entropy: entropy.clone(),
		issuer: issuer.clone(),
	}));
	let refresh = Arc::new(RefreshGrant::new(RefreshGrantPorts {
		clients: clients.clone(),
		accounts: accounts.clone(),
		tokens: backend.tokens.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
		entropy,
		issuer: issuer.clone(),
	}));
	let server =
		|uri: &str, id: &str| ResourceServer::new(ResourceUri::parse(uri).unwrap(), client_id(id));
	let machine = Arc::new(ClientCredentialsGrant::new(ClientCredentialsPorts {
		clients: clients.clone(),
		uow: backend.uow.clone(),
		clock: clock.clone(),
		catalog: Arc::new(
			ResourceCatalog::new(
				vec![server(API, "api"), server(BILLING, "billing")],
				&ResourceUri::parse(API).unwrap(),
			)
			.unwrap(),
		),
		issuer,
	}));
	World {
		backend,
		exchange,
		refresh,
		machine,
		clients,
		accounts,
		signer,
		clock,
		keys,
	}
}

fn form(pairs: &[(&str, &str)]) -> RequestForm {
	RequestForm::new(
		pairs
			.iter()
			.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
			.collect(),
	)
}

fn good(code: &Code) -> Vec<(&str, &str)> {
	vec![
		("grant_type", "authorization_code"),
		("code", code.value.expose()),
		("redirect_uri", CB),
		("code_verifier", VERIFIER),
	]
}

impl World {
	async fn store(&self, code: &Code) {
		let claims = RequestedClaims {
			userinfo: Vec::new(),
			id_token: code
				.id_token_claims
				.iter()
				.map(|name| RequestedClaim {
					name: (*name).to_owned(),
					essential: false,
					values: Vec::new(),
				})
				.collect(),
		};
		let stored = AuthorizationCode::restore(AuthorizationCodeData {
			hash: code.value.hash(),
			client_id: client_id("app-web"),
			redirect_uri: RedirectUri::restore(CB).unwrap(),
			code_challenge: CodeChallenge::restore(CHALLENGE).unwrap(),
			scopes: ScopeSet::parse(code.scopes).unwrap(),
			resources: ResourceSet::new(
				code.resources
					.iter()
					.map(|uri| ResourceUri::parse(uri).unwrap()),
			)
			.unwrap(),
			nonce: code.nonce.map(|n| Nonce::parse(n).unwrap()),
			claims,
			authentication: UserAuthentication {
				sub: Subject::parse(SUB).unwrap(),
				auth_time: Timestamp::from_epoch_secs(AUTH_TIME),
				acr: Acr::Mfa,
				amr: Amr::new(vec!["pwd".into(), "otp".into(), "mfa".into()]).unwrap(),
				sid: SessionId::parse("s-1").unwrap(),
			},
			issued_at: at(0),
			expires_at: at(60),
			redeemed_at: None,
			revocation: None,
		})
		.unwrap();
		let mut tx = self.backend.uow.begin().await.unwrap();
		tx.codes().insert(&stored).await.unwrap();
		tx.commit().await.unwrap();
	}

	async fn handle(
		&self,
		handler: &dyn GrantHandler,
		client: &RegisteredClient,
		pairs: &[(&str, &str)],
	) -> Result<TokenResponse, GrantError> {
		let form = form(pairs);
		let context = AuditContext {
			ip: Some("203.0.113.10".parse().unwrap()),
			correlation_id: None,
		};
		handler
			.handle(GrantRequest {
				client,
				form: &form,
				context: &context,
			})
			.await
	}

	async fn registered(&self, client: &str) -> RegisteredClient {
		self.clients.find(client).await.unwrap().unwrap()
	}

	async fn send(
		&self,
		client: &str,
		pairs: &[(&str, &str)],
	) -> Result<TokenResponse, GrantError> {
		let client = self.registered(client).await;
		self.handle(self.exchange.as_ref(), &client, pairs).await
	}

	async fn redeem(&self, code: &Code) -> TokenResponse {
		self.send("app-web", &good(code))
			.await
			.expect("the exchange succeeds")
	}

	/// The claims of a JWT that the published keys verify.
	fn verified(&self, jwt: &str, alg: SigningAlg, typ: &str) -> Value {
		let jws = RustCryptoClientJose::new(Arc::new(OsEntropy))
			.verify(jwt, &self.keys, &[alg])
			.expect("signed by the issuer");
		assert_eq!(jws.typ.as_deref(), Some(typ));
		serde_json::from_slice(&jws.payload).unwrap()
	}

	async fn record(&self, access_token: &str) -> AccessToken {
		let claims = self.verified(access_token, SigningAlg::Rs256, "at+jwt");
		let jti = Jti::parse(claims["jti"].as_str().unwrap()).unwrap();
		self.backend
			.tokens
			.access_token(&jti)
			.await
			.unwrap()
			.expect("recorded")
	}

	async fn family(&self, refresh_token: &str) -> RefreshFamily {
		let value = RefreshTokenValue::parse(refresh_token).unwrap();
		self.backend
			.tokens
			.family_of_token(&value.hash())
			.await
			.unwrap()
			.expect("stored family")
	}
}

fn refused(result: Result<TokenResponse, GrantError>, error: ProtocolError) {
	assert_eq!(result.unwrap_err(), GrantError::Refused(error));
}

// ---- Races with a bulk revocation (decision D-13) -----------------------------

impl World {
	fn notices(&self) -> Arc<RevocationNotices> {
		Arc::new(RevocationNotices::new(
			self.backend.uow.clone(),
			self.clock.clone(),
		))
	}

	/// Stops `issuance` once it holds its locks, starts `revocation`, which
	/// must wait for it, and lets both end.
	async fn race<I, R>(&self, issuance: I, revocation: R) -> (I::Output, R::Output)
	where
		I: Future + Send + 'static,
		R: Future + Send + 'static,
		I::Output: Send + 'static,
		R::Output: Send + 'static,
	{
		let gate = self.signer.hold.clone().lock_owned().await;
		// A permit left by an earlier signature is not this one.
		let _ = tokio::time::timeout(Duration::ZERO, self.signer.entered.notified()).await;
		let issuing = tokio::spawn(issuance);
		tokio::time::timeout(Duration::from_secs(10), self.signer.entered.notified())
			.await
			.expect("the issuance reached the signer");
		let revoking = tokio::spawn(revocation);
		tokio::time::sleep(Duration::from_millis(300)).await;
		assert!(!revoking.is_finished(), "the revocation must wait");
		drop(gate);
		(issuing.await.unwrap(), revoking.await.unwrap())
	}
}

async fn spawned(
	handler: Arc<dyn GrantHandler>,
	client: RegisteredClient,
	form: RequestForm,
) -> Result<TokenResponse, GrantError> {
	let context = AuditContext::default();
	handler
		.handle(GrantRequest {
			client: &client,
			form: &form,
			context: &context,
		})
		.await
}

/// No row exists yet for a `client_credentials` token: only the advisory lock
/// makes the sweep see it.
async fn a_sweep_racing_client_credentials_misses_nothing(w: World) {
	let service = w.service("api.read");
	// Something active, so the sweep looks at the client.
	let before = w.credentials(&service, &[]).await.expect("issued");
	let issuance = spawned(
		w.machine.clone(),
		service.clone(),
		form(&[("grant_type", "client_credentials")]),
	);
	let sweep = SuspensionSweep::new(
		w.backend.tokens.clone(),
		w.clients.clone(),
		w.backend.uow.clone(),
		w.clock.clone(),
	);
	// The suspension arrives once the issuance read the client.
	let (clients, suspended) = (w.clients.clone(), service.client_id.clone());
	let revocation = async move {
		for client in clients.0.lock().unwrap().iter_mut() {
			if client.client_id == suspended {
				client.state = ClientState::Suspended;
				client.tokens_invalid_before = Some(at(10));
			}
		}
		sweep.run().await
	};
	let (issued, report) = w.race(issuance, revocation).await;
	let issued = issued.expect("it was issued before the suspension");
	assert_eq!(report.unwrap().revoked, 2);
	for token in [&before.access_token, &issued.access_token] {
		assert_eq!(
			w.cause(token).await,
			Some(RevocationCause::ClientSuspension)
		);
	}
}

/// The notice arrives after the exchange checked the account.
async fn an_account_removal_racing_an_exchange_misses_nothing(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	let issuance = spawned(
		w.exchange.clone(),
		w.registered("app-web").await,
		form(&good(&code)),
	);
	let notices = w.notices();
	let (issued, revoked) = w
		.race(issuance, async move {
			notices
				.account_removed(&Subject::parse(SUB).unwrap(), AccountState::Deleted)
				.await
		})
		.await;
	let issued = issued.expect("exchanged");
	// The family, the access token and its ID token.
	assert_eq!(revoked.unwrap(), 3);
	assert!(w.cause(&issued.access_token).await.is_some());
	let family = w.family(&token_of(&issued)).await;
	assert!(!family.is_active(at(11), None));
}

/// FR-126 with a refresh in progress: what it issues is revoked too.
async fn a_closed_session_racing_a_refresh_misses_nothing(w: World) {
	let first = family(&w, 1).await;
	let old = token_of(&first);
	let issuance = spawned(
		w.refresh.clone(),
		w.registered("app-web").await,
		form(&[("grant_type", "refresh_token"), ("refresh_token", &old)]),
	);
	let notices = w.notices();
	let (rotated, ended) = w
		.race(issuance, async move {
			notices
				.session_ended(&SessionId::parse("s-1").unwrap(), RevocationCause::Logout)
				.await
		})
		.await;
	let rotated = rotated.expect("rotated");
	ended.unwrap();
	assert_eq!(
		w.cause(&rotated.access_token).await,
		Some(RevocationCause::Logout)
	);
	refused(
		w.rotate(&token_of(&rotated)).await,
		ProtocolError::InvalidGrant,
	);
}

// ---- Refresh tokens ---------------------------------------------------------

const DAY: i64 = 86_400;

/// A family of `app-web` born at `T0 + 10` from a real code exchange, and its
/// first answer.
async fn family_of(w: &World, code: Code) -> TokenResponse {
	w.store(&code).await;
	w.redeem(&code).await
}

async fn family(w: &World, seed: u8) -> TokenResponse {
	family_of(w, Code::new(seed)).await
}

fn token_of(response: &TokenResponse) -> String {
	response.refresh_token.clone().expect("a refresh token")
}

impl World {
	async fn refresh_as(
		&self,
		client: &str,
		token: &str,
		extra: &[(&str, &str)],
	) -> Result<TokenResponse, GrantError> {
		let client = self.registered(client).await;
		let mut pairs = vec![("grant_type", "refresh_token"), ("refresh_token", token)];
		pairs.extend_from_slice(extra);
		self.handle(self.refresh.as_ref(), &client, &pairs).await
	}

	async fn rotate(&self, token: &str) -> Result<TokenResponse, GrantError> {
		self.refresh_as("app-web", token, &[]).await
	}

	fn access(&self, response: &TokenResponse) -> Value {
		self.verified(&response.access_token, SigningAlg::Rs256, "at+jwt")
	}

	async fn cause(&self, access_token: &str) -> Option<RevocationCause> {
		let token = self.record(access_token).await;
		token.data().revocation.map(|r| r.cause)
	}

	async fn rejections(&self) -> usize {
		self.backend
			.audit_types()
			.await
			.iter()
			.filter(|kind| *kind == "refresh_reuse")
			.count()
	}
}

/// FR-063, FR-067 to FR-069, FR-115, BR-029.
async fn a_refresh_rotates_the_token_and_keeps_the_grant(w: World) {
	let first = family(&w, 1).await;
	let old = token_of(&first);
	w.clock.advance_secs(9 * DAY);
	let now = T0 + 10 + 9 * DAY;
	let response = w.rotate(&old).await.expect("rotated");
	assert_eq!(response.scope, "openid profile offline_access");
	assert_eq!(response.expires_in, 900);
	let new = token_of(&response);
	assert_ne!(new, old);

	let access = w.access(&response);
	assert_eq!(
		access,
		json!({
			"iss": ISSUER, "sub": SUB, "client_id": "app-web", "aud": [API, ISSUER],
			"iat": now, "exp": now + 900, "jti": access["jti"],
			"scope": "openid profile offline_access",
			"auth_time": AUTH_TIME, "acr": "mfa",
		})
	);
	let id = w.verified(
		response.id_token.as_deref().expect("an ID token"),
		SigningAlg::Es256,
		"JWT",
	);
	assert_eq!(id["sub"], SUB);
	assert_eq!(id["auth_time"], AUTH_TIME);
	assert_eq!(id["acr"], "mfa");
	assert_eq!(id["amr"], json!(["pwd", "otp", "mfa"]));
	assert_eq!(id["sid"], "s-1");
	assert_eq!(id["iat"], now);
	assert_eq!(id.get("nonce"), None);

	// The same family, with the same expiry.
	let stored = w.family(&new).await;
	assert_eq!(
		w.family(&old).await.data().family.id,
		stored.data().family.id
	);
	assert_eq!(stored.data().expires_at, at(10 + 30 * DAY));
	assert!(stored.data().revocation.is_none());
	assert_eq!(
		w.record(&response.access_token).await.data().token.origin,
		AccessTokenOrigin::AuthorizationCode {
			code: Code::new(1).value.hash(),
			family: Some(stored.data().family.id.clone()),
		}
	);
	let mut types = w.backend.audit_types().await.split_off(3);
	types.sort();
	assert_eq!(
		types,
		[
			"access_token_issued",
			"id_token_issued",
			"refresh_token_issued"
		]
	);
	// The new one rotates in turn.
	w.rotate(&new).await.expect("rotated again");
}

/// FR-064, BR-006, FR-116, FR-117, FR-139.
async fn a_rotated_token_revokes_the_family_and_its_access_tokens(w: World) {
	let first = family(&w, 1).await;
	let untouched = family(&w, 2).await;
	let second = w.rotate(&token_of(&first)).await.unwrap();

	refused(
		w.rotate(&token_of(&first)).await,
		ProtocolError::InvalidGrant,
	);

	let stored = w.family(&token_of(&second)).await;
	let revocation = stored.data().revocation.expect("revoked");
	assert_eq!(revocation.cause, RevocationCause::RefreshTokenReuse);
	for access in [&first.access_token, &second.access_token] {
		assert_eq!(
			w.cause(access).await,
			Some(RevocationCause::RefreshTokenReuse)
		);
	}
	assert_eq!(w.cause(&untouched.access_token).await, None);
	refused(
		w.rotate(&token_of(&second)).await,
		ProtocolError::InvalidGrant,
	);

	let published = w.backend.published().await;
	let revoked = published
		.iter()
		.find(|(kind, _)| kind == "tokens_revoked_refresh_token_reuse")
		.expect("the revocation is published");
	assert_eq!(revoked.1["sub"], SUB);
	assert_eq!(revoked.1["client_ids"], json!(["app-web"]));
	let rejected = published
		.iter()
		.find(|(kind, _)| kind == "refresh_reuse")
		.expect("the rejection is published");
	assert_eq!(rejected.1["client_id"], "app-web");
	assert_eq!(rejected.1["ip"], "203.0.113.10");
	let all = format!("{published:?}");
	assert!(!all.contains(&token_of(&first)), "{all}");
}

/// Decision D-10: another authenticated client presenting a rotated token
/// still revokes; so do a suspended account or a scope that is too wide.
async fn reuse_is_detected_whoever_presents_it_and_however(w: World) {
	for (seed, client, extra) in [
		(1, "app-otra", ""),
		(2, "app-web", "openid email"),
		(3, "app-web", "\""),
	] {
		let first = family(&w, seed).await;
		let second = w.rotate(&token_of(&first)).await.unwrap();
		w.accounts.inactive.store(seed == 2, Ordering::SeqCst);
		let extra: Vec<(&str, &str)> = if extra.is_empty() {
			Vec::new()
		} else {
			vec![("scope", extra)]
		};
		refused(
			w.refresh_as(client, &token_of(&first), &extra).await,
			ProtocolError::InvalidGrant,
		);
		w.accounts.inactive.store(false, Ordering::SeqCst);
		assert_eq!(
			w.cause(&second.access_token).await,
			Some(RevocationCause::RefreshTokenReuse),
			"case {seed}"
		);
	}
	assert_eq!(w.rejections().await, 3);
}

/// FR-065: `invalid_grant`, and nothing changes.
async fn an_unusable_refresh_token_is_invalid_grant(w: World) {
	let first = family(&w, 1).await;
	let token = token_of(&first);
	let unknown = RefreshTokenValue::from_entropy([9; 32]);
	let before = w.backend.audit_types().await;
	for wrong in [unknown.expose(), "rt-inexistente"] {
		refused(w.rotate(wrong).await, ProtocolError::InvalidGrant);
	}
	refused(
		w.refresh_as("app-otra", &token, &[]).await,
		ProtocolError::InvalidGrant,
	);
	refused(w.rotate("").await, ProtocolError::InvalidRequest);
	w.clock.advance_secs(30 * DAY - 1);
	let last = w.rotate(&token).await.expect("still alive");
	w.clock.advance_secs(1);
	refused(
		w.rotate(&token_of(&last)).await,
		ProtocolError::InvalidGrant,
	);
	assert_eq!(w.rejections().await, 0);
	assert_eq!(w.backend.audit_types().await.len(), before.len() + 3);
}

/// FR-066: a subset is granted to the new access token only.
async fn the_scope_may_be_narrowed_and_never_widened(w: World) {
	let token = token_of(&family(&w, 1).await);
	for wider in ["openid email", "admin", " ", "\""] {
		refused(
			w.refresh_as("app-web", &token, &[("scope", wider)]).await,
			ProtocolError::InvalidScope,
		);
	}
	let narrowed = w
		.refresh_as("app-web", &token, &[("scope", "openid")])
		.await
		.expect("narrowed");
	assert_eq!(narrowed.scope, "openid");
	assert_eq!(w.access(&narrowed)["scope"], "openid");
	assert!(narrowed.id_token.is_some());
	// The family keeps what was consented (RFC 6749, section 6).
	let without = w
		.refresh_as("app-web", &token_of(&narrowed), &[("scope", "profile")])
		.await
		.expect("narrowed again");
	assert_eq!(without.id_token, None);
	assert_eq!(w.access(&without)["aud"], json!([API]));
	let whole = w.rotate(&token_of(&without)).await.unwrap();
	assert_eq!(whole.scope, "openid profile offline_access");
}

/// FR-022, FR-023.
async fn a_refresh_narrows_the_resources_and_never_widens_them(w: World) {
	let mut code = Code::new(1);
	code.resources = &[API, BILLING];
	code.scopes = "profile offline_access";
	let token = token_of(&family_of(&w, code).await);
	refused(
		w.refresh_as("app-web", &token, &[("resource", "https://otro.yimall.co")])
			.await,
		ProtocolError::InvalidTarget,
	);
	let narrowed = w
		.refresh_as("app-web", &token, &[("resource", BILLING)])
		.await
		.expect("the token was not spent");
	assert_eq!(w.access(&narrowed)["aud"], json!([BILLING]));
	let whole = w.rotate(&token_of(&narrowed)).await.unwrap();
	assert_eq!(w.access(&whole)["aud"], json!([API, BILLING]));
}

/// FR-105, FR-128, FR-129, D-05.
async fn the_refresh_needs_a_usable_client_and_account(w: World) {
	let token = token_of(&family(&w, 1).await);
	let before = w.backend.audit_types().await;
	w.accounts.inactive.store(true, Ordering::SeqCst);
	refused(w.rotate(&token).await, ProtocolError::InvalidGrant);
	w.accounts.inactive.store(false, Ordering::SeqCst);

	// Suspended between the authentication of the client and the issuance.
	let active = w.registered("app-web").await;
	w.clients.0.lock().unwrap()[0].state = ClientState::Suspended;
	let pairs = [("refresh_token", token.as_str())];
	refused(
		w.handle(w.refresh.as_ref(), &active, &pairs).await,
		ProtocolError::InvalidGrant,
	);
	w.clients.0.lock().unwrap()[0].state = ClientState::Active;
	assert_eq!(w.backend.audit_types().await, before);

	// Reactivated: what was issued before the suspension stays dead.
	w.clients.0.lock().unwrap()[0].tokens_invalid_before = Some(at(10));
	refused(w.rotate(&token).await, ProtocolError::InvalidGrant);
	w.clients.0.lock().unwrap()[0].tokens_invalid_before = None;
	w.rotate(&token).await.expect("the token was not spent");
}

/// FR-120, BR-027: without a signature the token is not rotated.
async fn a_refresh_that_cannot_be_signed_does_not_rotate(w: World) {
	let token = token_of(&family(&w, 1).await);
	let before = w.backend.audit_types().await;
	w.signer.broken.store(true, Ordering::SeqCst);
	let result = w.rotate(&token).await;
	assert!(
		matches!(result, Err(GrantError::Unavailable(_))),
		"{result:?}"
	);
	w.signer.broken.store(false, Ordering::SeqCst);
	assert_eq!(w.backend.audit_types().await, before);
	w.rotate(&token).await.expect("the token was not spent");
}

/// FR-063, FR-064, D-13, D-14.
async fn of_two_simultaneous_refreshes_one_rotates_and_the_family_dies(w: World) {
	for seed in 1..=4 {
		let first = family(&w, seed).await;
		let token = token_of(&first);
		let barrier = Arc::new(Barrier::new(2));
		let attempt = || {
			let (refresh, barrier) = (w.refresh.clone(), barrier.clone());
			let (web, form) = (client("app-web"), form(&[("refresh_token", &token)]));
			tokio::spawn(async move {
				barrier.wait().await;
				refresh
					.handle(GrantRequest {
						client: &web,
						form: &form,
						context: &AuditContext::default(),
					})
					.await
			})
		};
		let (one, two) = tokio::join!(attempt(), attempt());
		let (mut won, mut lost) = (Vec::new(), Vec::new());
		for result in [one.unwrap(), two.unwrap()] {
			match result {
				Ok(response) => won.push(response),
				Err(error) => lost.push(error),
			}
		}
		assert_eq!(won.len(), 1, "{lost:?}");
		assert_eq!(lost, [GrantError::Refused(ProtocolError::InvalidGrant)]);
		assert!(
			w.family(&token_of(&won[0]))
				.await
				.data()
				.revocation
				.is_some(),
			"round {seed}"
		);
		for access in [&first.access_token, &won[0].access_token] {
			assert_eq!(
				w.cause(access).await,
				Some(RevocationCause::RefreshTokenReuse)
			);
		}
	}
}

// ---- Client credentials -----------------------------------------------------

const SVC: &str = "svc-sync";
const RESERVED: [&str; 4] = ["openid", "profile", "email", "offline_access"];

impl World {
	/// Registers (or replaces) the machine client.
	fn service(&self, scopes: &str) -> RegisteredClient {
		let mut service = client(SVC);
		service.grant_types = vec!["client_credentials".to_owned()];
		service.scopes = ScopeSet::parse(scopes).unwrap();
		let mut clients = self.clients.0.lock().unwrap();
		clients.retain(|c| c.client_id != service.client_id);
		clients.push(service.clone());
		service
	}

	async fn credentials(
		&self,
		client: &RegisteredClient,
		extra: &[(&str, &str)],
	) -> Result<TokenResponse, GrantError> {
		let mut pairs = vec![("grant_type", "client_credentials")];
		pairs.extend_from_slice(extra);
		self.handle(self.machine.as_ref(), client, &pairs).await
	}
}

/// FR-021, FR-071, FR-073 to FR-075, FR-115, BR-007, D-04.
async fn client_credentials_issues_only_an_access_token_of_the_client(w: World) {
	let service = w.service("openid orders.read profile email offline_access orders.write");
	let response = w.credentials(&service, &[]).await.expect("issued");
	assert_eq!(response.scope, "orders.read orders.write");
	assert_eq!(response.expires_in, 900);
	assert_eq!(response.id_token, None);
	assert_eq!(response.refresh_token, None);
	let access = w.access(&response);
	assert_eq!(
		access,
		json!({
			"iss": ISSUER, "sub": SVC, "client_id": SVC, "aud": [API],
			"iat": T0 + 10, "exp": T0 + 910, "jti": access["jti"],
			"scope": "orders.read orders.write",
		})
	);
	let stored = w.record(&response.access_token).await;
	assert_eq!(
		stored.data().token.origin,
		AccessTokenOrigin::ClientCredentials
	);
	assert_eq!(stored.data().token.subject.user(), None);
	assert_eq!(w.backend.audit_types().await, ["access_token_issued"]);
	assert!(w.backend.published().await.is_empty());
}

/// D-04: the requested ones that are registered, never the user ones.
async fn client_credentials_grants_the_requested_registered_scopes(w: World) {
	let service = w.service("openid profile email offline_access orders.read orders.write");
	let response = w
		.credentials(&service, &[("scope", "openid orders.write admin")])
		.await
		.expect("issued");
	assert_eq!(response.scope, "orders.write");
	for nothing in ["admin", "openid profile email offline_access", " ", "\""] {
		refused(
			w.credentials(&service, &[("scope", nothing)]).await,
			ProtocolError::InvalidScope,
		);
	}
	for reserved in RESERVED {
		refused(
			w.credentials(&service, &[("scope", reserved)]).await,
			ProtocolError::InvalidScope,
		);
	}
	let only_reserved = w.service("openid offline_access");
	refused(
		w.credentials(&only_reserved, &[]).await,
		ProtocolError::InvalidScope,
	);
	assert_eq!(w.backend.audit_types().await, ["access_token_issued"]);
}

/// FR-145: open registration only ever gets `ssf.manage`.
async fn an_open_registration_client_only_gets_ssf_manage(w: World) {
	let mut service = w.service("ssf.manage orders.read");
	service.open_registration = true;
	w.clients
		.0
		.lock()
		.unwrap()
		.last_mut()
		.unwrap()
		.open_registration = true;
	for other in ["orders.read", "ssf.manage orders.read", "ssf.manage admin"] {
		refused(
			w.credentials(&service, &[("scope", other)]).await,
			ProtocolError::InvalidScope,
		);
	}
	assert!(w.backend.audit_types().await.is_empty());
	for extra in [&[("scope", "ssf.manage")][..], &[]] {
		let response = w.credentials(&service, extra).await.expect("issued");
		assert_eq!(response.scope, "ssf.manage");
	}
	w.clients.0.lock().unwrap().last_mut().unwrap().scopes =
		ScopeSet::parse("orders.read").unwrap();
	refused(
		w.credentials(&service, &[]).await,
		ProtocolError::InvalidScope,
	);
}

/// FR-020, FR-021.
async fn client_credentials_resolves_the_resources_of_the_catalog(w: World) {
	let service = w.service("orders.read");
	let response = w
		.credentials(&service, &[("resource", BILLING), ("resource", API)])
		.await
		.expect("issued");
	assert_eq!(w.access(&response)["aud"], json!([BILLING, API]));
	refused(
		w.credentials(&service, &[("resource", "https://otro.yimall.co")])
			.await,
		ProtocolError::InvalidTarget,
	);
}

/// FR-070, FR-052, FR-105.
async fn client_credentials_needs_an_active_confidential_client(w: World) {
	let mut public = w.service("orders.read");
	public.auth_method = AuthMethod::None;
	w.clients.0.lock().unwrap().last_mut().unwrap().auth_method = AuthMethod::None;
	refused(
		w.credentials(&public, &[]).await,
		ProtocolError::UnauthorizedClient,
	);
	// Suspended between its authentication and the issuance.
	let service = w.service("orders.read");
	w.clients.0.lock().unwrap().last_mut().unwrap().state = ClientState::Suspended;
	refused(
		w.credentials(&service, &[]).await,
		ProtocolError::InvalidClient,
	);
	assert_eq!(
		w.backend.audit_types().await,
		["client_authentication_failed"]
	);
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
	a_sweep_racing_client_credentials_misses_nothing,
	an_account_removal_racing_an_exchange_misses_nothing,
	a_closed_session_racing_a_refresh_misses_nothing,
	a_refresh_rotates_the_token_and_keeps_the_grant,
	a_rotated_token_revokes_the_family_and_its_access_tokens,
	reuse_is_detected_whoever_presents_it_and_however,
	an_unusable_refresh_token_is_invalid_grant,
	the_scope_may_be_narrowed_and_never_widened,
	a_refresh_narrows_the_resources_and_never_widens_them,
	the_refresh_needs_a_usable_client_and_account,
	a_refresh_that_cannot_be_signed_does_not_rotate,
	of_two_simultaneous_refreshes_one_rotates_and_the_family_dies,
	client_credentials_issues_only_an_access_token_of_the_client,
	client_credentials_grants_the_requested_registered_scopes,
	an_open_registration_client_only_gets_ssf_manage,
	client_credentials_resolves_the_resources_of_the_catalog,
	client_credentials_needs_an_active_confidential_client,
);
