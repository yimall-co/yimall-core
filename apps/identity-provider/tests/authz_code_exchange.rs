//! The `authorization_code` grant (US-009, US-012): the real signer of
//! `key-management` and the in-memory and PostgreSQL storage (the latter only
//! with `TEST_DATABASE_URL`, also read from `.env.local`; each test in its own
//! temporary schema).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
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
use identity_provider::key_management::application::ports::{JoseCrypto, KeyGenerator};
use identity_provider::key_management::domain::{Algorithm, ContentEncryption};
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
use sha2::{Digest, Sha256, Sha512};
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

/// The signer of `key-management`, which the test can turn off for one
/// algorithm.
struct Signer {
	real: KeyManagementSigner,
	broken: Mutex<Option<SigningAlg>>,
}

#[async_trait]
impl TokenSigner for Signer {
	async fn sign(
		&self,
		alg: SigningAlg,
		typ: Option<&str>,
		claims: &[u8],
	) -> Result<String, DomainError> {
		if *self.broken.lock().unwrap() == Some(alg) {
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
		broken: Mutex::new(None),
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
		entropy,
		issuer,
	}));
	World {
		backend,
		exchange,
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

/// `good` with one parameter replaced, or removed with `None`.
fn with<'a>(code: &'a Code, name: &'a str, value: Option<&'a str>) -> Vec<(&'a str, &'a str)> {
	let mut pairs = good(code);
	pairs.retain(|(k, _)| *k != name);
	pairs.extend(value.map(|v| (name, v)));
	pairs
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

	async fn send(
		&self,
		client: &str,
		pairs: &[(&str, &str)],
	) -> Result<TokenResponse, GrantError> {
		let client = self.clients.find(client).await.unwrap().unwrap();
		let form = form(pairs);
		let context = AuditContext {
			ip: Some("203.0.113.10".parse().unwrap()),
			correlation_id: None,
		};
		self.exchange
			.handle(GrantRequest {
				client: &client,
				form: &form,
				context: &context,
			})
			.await
	}

	async fn redeem(&self, code: &Code) -> TokenResponse {
		self.send("app-web", &good(code))
			.await
			.expect("the exchange succeeds")
	}

	async fn redeemed(&self, code: &Code) -> bool {
		let mut tx = self.backend.uow.begin().await.unwrap();
		tx.codes()
			.find_for_update(&code.value.hash())
			.await
			.unwrap()
			.unwrap()
			.data()
			.redeemed_at
			.is_some()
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

fn half_hash(alg: SigningAlg, value: &str) -> String {
	let digest = match alg {
		SigningAlg::EdDsa => Sha512::digest(value).to_vec(),
		_ => Sha256::digest(value).to_vec(),
	};
	URL_SAFE_NO_PAD.encode(&digest[..digest.len() / 2])
}

// ---- Tests ------------------------------------------------------------------

/// FR-060 to FR-062, FR-073 to FR-076, FR-080, FR-115.
async fn a_valid_exchange_issues_the_tokens_of_the_specification(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	let response = w.redeem(&code).await;
	assert_eq!(response.expires_in, 900);
	assert_eq!(response.scope, "openid profile offline_access");

	let access = w.verified(&response.access_token, SigningAlg::Rs256, "at+jwt");
	let jti = access["jti"].as_str().unwrap().to_owned();
	assert!(jti.len() >= 22);
	assert_eq!(
		access,
		json!({
			"iss": ISSUER, "sub": SUB, "client_id": "app-web", "aud": [API, ISSUER],
			"iat": T0 + 10, "exp": T0 + 910, "jti": jti,
			"scope": "openid profile offline_access",
			"auth_time": AUTH_TIME, "acr": "mfa",
		})
	);

	let id = w.verified(
		response.id_token.as_deref().expect("an ID token"),
		SigningAlg::Es256,
		"JWT",
	);
	let id_jti = id["jti"].as_str().unwrap().to_owned();
	assert_ne!(id_jti, jti);
	assert_eq!(
		id,
		json!({
			"iss": ISSUER, "sub": SUB, "aud": "app-web",
			"iat": T0 + 10, "exp": T0 + 910, "jti": id_jti,
			"auth_time": AUTH_TIME, "acr": "mfa", "amr": ["pwd", "otp", "mfa"],
			"nonce": "n-1", "sid": "s-1",
			"at_hash": half_hash(SigningAlg::Es256, &response.access_token),
		})
	);

	assert!(w.redeemed(&code).await);
	let refresh = response.refresh_token.expect("a refresh token");
	let family = w.family(&refresh).await;
	assert_eq!(family.data().family.code, code.value.hash());
	assert_eq!(family.data().expires_at, at(10 + 30 * 86_400));
	assert_eq!(family.data().family.resources.to_strings(), [API]);
	let stored = w.record(&response.access_token).await;
	assert_eq!(
		stored.data().token.origin,
		AccessTokenOrigin::AuthorizationCode {
			code: code.value.hash(),
			family: Some(family.data().family.id.clone()),
		}
	);
	assert_eq!(
		stored.data().token.id_token_jti.as_ref().unwrap().as_str(),
		id_jti
	);
	assert_eq!(stored.data().expires_at, at(910));
	let mut types = w.backend.audit_types().await;
	types.sort();
	assert_eq!(
		types,
		[
			"access_token_issued",
			"id_token_issued",
			"refresh_token_issued"
		]
	);
	assert!(w.backend.published().await.is_empty());
}

/// FR-055, FR-056, FR-045: nothing is issued and the code stays usable.
async fn a_code_of_another_client_or_uri_or_too_old_is_invalid_grant(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	let other = Code::new(2);
	refused(
		w.send("app-web", &good(&other)).await,
		ProtocolError::InvalidGrant,
	);
	refused(
		w.send("app-web", &with(&code, "code", Some("c-inexistente")))
			.await,
		ProtocolError::InvalidGrant,
	);
	refused(
		w.send("app-otra", &good(&code)).await,
		ProtocolError::InvalidGrant,
	);
	for uri in [Some("https://app.yimall.co/otra"), None] {
		refused(
			w.send("app-web", &with(&code, "redirect_uri", uri)).await,
			ProtocolError::InvalidGrant,
		);
	}
	refused(
		w.send("app-web", &with(&code, "code", None)).await,
		ProtocolError::InvalidRequest,
	);
	w.clock.advance_secs(50);
	refused(
		w.send("app-web", &good(&code)).await,
		ProtocolError::InvalidGrant,
	);
	assert!(!w.redeemed(&code).await);
	assert!(w.backend.audit_types().await.is_empty());
}

/// FR-057, FR-058, FR-117, A-09: a PKCE failure is audited and published and
/// does not spend the code.
async fn pkce_is_verified_and_its_failure_is_published(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	let long = "a".repeat(129);
	let plus = format!("{}+", "a".repeat(42));
	let short = "a".repeat(42);
	for verifier in [None, Some(&short), Some(&long), Some(&plus)] {
		refused(
			w.send(
				"app-web",
				&with(&code, "code_verifier", verifier.map(String::as_str)),
			)
			.await,
			ProtocolError::InvalidRequest,
		);
	}
	let wrong = "b".repeat(43);
	refused(
		w.send("app-web", &with(&code, "code_verifier", Some(&wrong)))
			.await,
		ProtocolError::InvalidGrant,
	);
	assert_eq!(w.backend.audit_types().await, ["pkce_failed"]);
	let published = w.backend.published().await;
	assert_eq!(published[0].0, "pkce_failed");
	assert_eq!(published[0].1["client_id"], "app-web");
	assert_eq!(published[0].1["ip"], "203.0.113.10");
	assert!(!published[0].1.to_string().contains(&wrong));
	assert!(!w.redeemed(&code).await);
	w.redeem(&code).await;
}

/// FR-059, BR-003, D-10, D-11, FR-116, FR-117, FR-139.
async fn reuse_revokes_everything_issued_with_the_code(w: World) {
	for (seed, second_client) in [(1, "app-web"), (2, "app-otra")] {
		let code = Code::new(seed);
		w.store(&code).await;
		let response = w.redeem(&code).await;
		let id = w.verified(
			response.id_token.as_deref().unwrap(),
			SigningAlg::Es256,
			"JWT",
		);
		let refresh = response.refresh_token.clone().unwrap();
		// The code of another exchange is not touched.
		let untouched = Code::new(seed + 100);
		w.store(&untouched).await;
		let kept = w.redeem(&untouched).await;

		// Reuse counts however the second presentation is made.
		let pairs = with(&code, "redirect_uri", Some("https://app.yimall.co/otra"));
		refused(
			w.send(second_client, &pairs).await,
			ProtocolError::InvalidGrant,
		);

		let token = w.record(&response.access_token).await;
		let revocation = token.data().revocation.expect("revoked");
		assert_eq!(revocation.cause, RevocationCause::CodeReuse);
		assert!(w.family(&refresh).await.data().revocation.is_some());
		let other = w.record(&kept.access_token).await;
		assert!(other.data().revocation.is_none());

		let published = w.backend.published().await;
		let revoked = published
			.iter()
			.rfind(|(kind, _)| kind == "tokens_revoked_code_reuse")
			.expect("the revocation is published");
		assert_eq!(revoked.1["sub"], SUB);
		assert_eq!(revoked.1["client_ids"], json!(["app-web"]));
		let listed = revoked.1["tokens"].to_string();
		assert!(listed.contains(id["jti"].as_str().unwrap()), "{listed}");
		assert!(listed.contains(token.data().token.jti.as_str()), "{listed}");
		let rejected = published
			.iter()
			.rfind(|(kind, _)| kind == "code_reuse")
			.expect("the rejection is published");
		assert_eq!(rejected.1["client_id"], second_client);
	}
}

/// FR-059, D-13, D-14.
async fn of_two_simultaneous_exchanges_one_gets_tokens_and_they_are_revoked(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	let barrier = Arc::new(Barrier::new(2));
	let attempt = || {
		let (exchange, barrier) = (w.exchange.clone(), barrier.clone());
		let (web, form) = (client("app-web"), form(&good(&code)));
		tokio::spawn(async move {
			barrier.wait().await;
			exchange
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
	let token = w.record(&won[0].access_token).await;
	assert!(token.data().revocation.is_some());
	let refresh = won[0].refresh_token.as_deref().unwrap();
	assert!(w.family(refresh).await.data().revocation.is_some());
}

/// FR-105, FR-128, FR-129, D-05.
async fn the_account_and_the_client_have_to_be_usable(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	w.accounts.inactive.store(true, Ordering::SeqCst);
	refused(
		w.send("app-web", &good(&code)).await,
		ProtocolError::InvalidGrant,
	);
	w.accounts.inactive.store(false, Ordering::SeqCst);

	// Suspended between the authentication of the client and the issuance.
	let active = client("app-web");
	w.clients.0.lock().unwrap()[0].state = ClientState::Suspended;
	let form = form(&good(&code));
	refused(
		w.exchange
			.handle(GrantRequest {
				client: &active,
				form: &form,
				context: &AuditContext::default(),
			})
			.await,
		ProtocolError::InvalidGrant,
	);
	w.clients.0.lock().unwrap()[0].state = ClientState::Active;
	assert!(!w.redeemed(&code).await);

	// Reactivated: what was issued before the suspension stays dead.
	w.clients.0.lock().unwrap()[0].tokens_invalid_before = Some(at(5));
	refused(
		w.send("app-web", &good(&code)).await,
		ProtocolError::InvalidGrant,
	);
	assert!(w.backend.audit_types().await.is_empty());
}

/// FR-022, FR-023, FR-075.
async fn resource_narrows_the_audience_and_never_widens_it(w: World) {
	let mut code = Code::new(1);
	code.resources = &[API, BILLING];
	code.scopes = "profile offline_access";
	w.store(&code).await;
	let mut pairs = good(&code);
	pairs.push(("resource", "https://otro.yimall.co"));
	refused(
		w.send("app-web", &pairs).await,
		ProtocolError::InvalidTarget,
	);
	assert!(!w.redeemed(&code).await);
	let response = w
		.send("app-web", &with(&code, "resource", Some(BILLING)))
		.await
		.unwrap();
	let access = w.verified(&response.access_token, SigningAlg::Rs256, "at+jwt");
	assert_eq!(access["aud"], json!([BILLING]));
	// The family keeps what was authorized (RFC 8707).
	let family = w.family(response.refresh_token.as_deref().unwrap()).await;
	assert_eq!(family.data().family.resources.to_strings(), [API, BILLING]);
}

/// FR-061, FR-062, BR-007.
async fn the_id_token_and_the_refresh_token_depend_on_what_was_granted(w: World) {
	let mut profile = Code::new(1);
	profile.scopes = "profile";
	w.store(&profile).await;
	let response = w.redeem(&profile).await;
	assert_eq!(response.id_token, None);
	assert_eq!(response.refresh_token, None);

	let mut online = Code::new(2);
	online.scopes = "openid profile";
	w.store(&online).await;
	let response = w.redeem(&online).await;
	assert!(response.id_token.is_some());
	assert_eq!(response.refresh_token, None);

	w.clients.0.lock().unwrap()[0].grant_types = vec!["authorization_code".to_owned()];
	let mut offline = Code::new(3);
	offline.scopes = "openid offline_access";
	w.store(&offline).await;
	assert_eq!(w.redeem(&offline).await.refresh_token, None);
}

/// FR-076, FR-079: only the claims asked for the ID token that the account
/// has; never a protocol claim from the account.
async fn the_id_token_carries_the_claims_asked_for_it(w: World) {
	let mut code = Code::new(1);
	code.nonce = None;
	code.id_token_claims = &[
		"email",
		"email_verified",
		"name",
		"preferred_username",
		"birthdate",
		"updated_at",
		"phone_number",
		"sub",
		"acr",
	];
	w.store(&code).await;
	let response = w.redeem(&code).await;
	let id = w.verified(
		response.id_token.as_deref().unwrap(),
		SigningAlg::Es256,
		"JWT",
	);
	assert_eq!(id["email"], "ana@yimall.co");
	assert_eq!(id["email_verified"], true);
	assert_eq!(id["birthdate"], "1990-05-17");
	assert_eq!(id["updated_at"], T0 - 3600);
	assert_eq!(id["sub"], SUB);
	assert_eq!(id["acr"], "mfa");
	for absent in [
		"nonce",
		"name",
		"preferred_username",
		"phone_number",
		"given_name",
	] {
		assert_eq!(id.get(absent), None, "{absent}");
	}
}

/// FR-077: `at_hash` follows the algorithm of the ID token.
async fn the_id_token_is_signed_with_the_algorithm_of_the_client(w: World) {
	for (seed, alg) in [(1, SigningAlg::EdDsa), (2, SigningAlg::Rs256)] {
		w.clients.0.lock().unwrap()[0].id_token_alg = alg;
		let code = Code::new(seed);
		w.store(&code).await;
		let response = w.redeem(&code).await;
		let id = w.verified(response.id_token.as_deref().unwrap(), alg, "JWT");
		assert_eq!(id["at_hash"], half_hash(alg, &response.access_token));
	}
}

/// FR-078.
async fn the_id_token_is_encrypted_when_the_client_registered_it(w: World) {
	let pair = RustCryptoKeyGenerator
		.generate(Algorithm::RsaOaep256)
		.await
		.unwrap();
	let mut jwk = pair.public_jwk.to_json();
	jwk["use"] = "enc".into();
	jwk["kid"] = "enc-1".into();
	{
		let mut clients = w.clients.0.lock().unwrap();
		clients[0].keys = ClientKeys::Inline(json!({"keys": [jwk]}));
		clients[0].id_token_encryption = Some(Encryption {
			alg: KeyWrapAlg::RsaOaep256,
			enc: ContentEnc::A256Gcm,
		});
	}
	let code = Code::new(1);
	w.store(&code).await;
	let response = w.redeem(&code).await;
	let jwe = response.id_token.unwrap();
	let parts: Vec<&str> = jwe.split('.').collect();
	assert_eq!(parts.len(), 5);
	let unb64 = |part: &str| URL_SAFE_NO_PAD.decode(part).unwrap();
	let header: Value = serde_json::from_slice(&unb64(parts[0])).unwrap();
	assert_eq!(
		header,
		json!({"alg": "RSA-OAEP-256", "enc": "A256GCM", "kid": "enc-1", "cty": "JWT"})
	);
	let cek = RustCryptoJose
		.unwrap_cek(Algorithm::RsaOaep256, &pair.private_key, &unb64(parts[1]))
		.unwrap();
	let clear = RustCryptoJose
		.decrypt_content(
			ContentEncryption::A256Gcm,
			&cek,
			&unb64(parts[2]),
			parts[0].as_bytes(),
			&unb64(parts[3]),
			&unb64(parts[4]),
		)
		.unwrap();
	let id = w.verified(
		std::str::from_utf8(&clear).unwrap(),
		SigningAlg::Es256,
		"JWT",
	);
	assert_eq!(id["sub"], SUB);
}

/// FR-120, BR-027: without a signature or an encryption nothing changes.
async fn a_token_that_cannot_be_made_does_not_spend_the_code(w: World) {
	let code = Code::new(1);
	w.store(&code).await;
	// The access token fails; then only the ID token.
	for alg in [SigningAlg::Rs256, SigningAlg::Es256] {
		*w.signer.broken.lock().unwrap() = Some(alg);
		let result = w.send("app-web", &good(&code)).await;
		assert!(
			matches!(result, Err(GrantError::Unavailable(_))),
			"{result:?}"
		);
	}
	*w.signer.broken.lock().unwrap() = None;
	// The client has no key to encrypt for.
	w.clients.0.lock().unwrap()[0].id_token_encryption = Some(Encryption {
		alg: KeyWrapAlg::RsaOaep,
		enc: ContentEnc::A256Gcm,
	});
	let result = w.send("app-web", &good(&code)).await;
	assert!(
		matches!(result, Err(GrantError::Unavailable(_))),
		"{result:?}"
	);
	w.clients.0.lock().unwrap()[0].id_token_encryption = None;
	assert!(!w.redeemed(&code).await);
	assert!(w.backend.audit_types().await.is_empty());
	w.redeem(&code).await;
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
	a_valid_exchange_issues_the_tokens_of_the_specification,
	a_code_of_another_client_or_uri_or_too_old_is_invalid_grant,
	pkce_is_verified_and_its_failure_is_published,
	reuse_revokes_everything_issued_with_the_code,
	of_two_simultaneous_exchanges_one_gets_tokens_and_they_are_revoked,
	the_account_and_the_client_have_to_be_usable,
	resource_narrows_the_audience_and_never_widens_it,
	the_id_token_and_the_refresh_token_depend_on_what_was_granted,
	the_id_token_carries_the_claims_asked_for_it,
	the_id_token_is_signed_with_the_algorithm_of_the_client,
	the_id_token_is_encrypted_when_the_client_registered_it,
	a_token_that_cannot_be_made_does_not_spend_the_code,
);
