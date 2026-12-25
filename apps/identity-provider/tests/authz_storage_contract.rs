//! Storage contract of `authorization` (T-03): the same functions run against
//! the in-memory adapters (always) and against PostgreSQL (only with
//! `TEST_DATABASE_URL`, also read from `.env.local`; each test in its own
//! temporary schema). The PostgreSQL-only checks are in `postgres_only`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use identity_provider::authorization::application::ports::{
	AuthMethod, ClientDirectory, ClientKeys, ClientState, ClientTrust, HousekeepingStore,
	PendingRequestQueries, PurgeReport, RegisteredClient, SessionEnded, SigningAlg,
	TokenAttemptQueries, TokenQueries, UnitOfWork,
};
use identity_provider::authorization::application::{
	RevocationNotices, SuspensionSweep, SweepReport, record,
};
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::authorization::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresOutboxStore, PostgresQueries, PostgresUnitOfWork, SCHEMA,
	connect_pool_in_schema, migrate, migration_count,
};
use identity_provider::authorization::infrastructure::spawn_authorization_maintenance;
use identity_provider::outbox::{OutboxStore, PendingMessage};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use tokio::sync::Barrier;

const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const OTHER_SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a11";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

// ---- Backends ---------------------------------------------------------------

enum Probe {
	Memory(InMemoryStore),
	Postgres(PgSchema),
}

struct Backend {
	uow: Arc<dyn UnitOfWork>,
	tokens: Arc<dyn TokenQueries>,
	pending: Arc<dyn PendingRequestQueries>,
	attempts: Arc<dyn TokenAttemptQueries>,
	housekeeping: Arc<dyn HousekeepingStore>,
	outbox: Arc<dyn OutboxStore>,
	probe: Probe,
}

impl Backend {
	fn memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			uow: Arc::new(store.clone()),
			tokens: Arc::new(store.clone()),
			pending: Arc::new(store.clone()),
			attempts: Arc::new(store.clone()),
			housekeeping: Arc::new(store.clone()),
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
			pending: Arc::new(queries.clone()),
			attempts: Arc::new(queries.clone()),
			housekeeping: Arc::new(queries),
			outbox: Arc::new(PostgresOutboxStore::new(schema.pool.clone())),
			probe: Probe::Postgres(schema),
		})
	}

	/// The `event_type` of the committed audit trail, in order.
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

	/// Makes the next `commit` that writes audit fail.
	async fn break_next_commit(&self) {
		match &self.probe {
			Probe::Memory(store) => store.fail_next_commit(),
			Probe::Postgres(pg) => pg
				.exec(
					"CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql AS \
					 $$ BEGIN RAISE EXCEPTION 'refused at commit'; END $$; \
					 CREATE CONSTRAINT TRIGGER refuse_commit AFTER INSERT ON audit_events \
					 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION refuse();",
				)
				.await
				.unwrap(),
		}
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

	async fn exec(&self, sql: &str) -> Result<(), sea_orm::DbErr> {
		self.pool
			.connection()
			.execute_unprepared(sql)
			.await
			.map(|_| ())
	}

	async fn count(&self, sql: &str) -> i64 {
		self.pool
			.connection()
			.query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
			.await
			.unwrap()
			.unwrap()
			.try_get_by_index(0)
			.unwrap()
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

// ---- Fixtures ---------------------------------------------------------------

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(1_800_000_000 + offset)
}

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

fn subject(raw: &str) -> Subject {
	Subject::parse(raw).unwrap()
}

fn session(raw: &str) -> SessionId {
	SessionId::parse(raw).unwrap()
}

fn authentication(sub: &str, sid: &str) -> UserAuthentication {
	UserAuthentication {
		sub: subject(sub),
		auth_time: at(0),
		acr: Acr::Mfa,
		amr: Amr::new(vec!["pwd".into(), "otp".into(), "mfa".into()]).unwrap(),
		sid: session(sid),
	}
}

fn scopes(raw: &str) -> ScopeSet {
	ScopeSet::parse(raw).unwrap()
}

fn resources() -> ResourceSet {
	ResourceSet::new([ResourceUri::parse("https://api.yimall.co").unwrap()]).unwrap()
}

fn claims() -> RequestedClaims {
	RequestedClaims {
		userinfo: vec![RequestedClaim {
			name: "email".into(),
			essential: false,
			values: Vec::new(),
		}],
		id_token: vec![RequestedClaim {
			name: "acr".into(),
			essential: true,
			values: vec!["mfa".into()],
		}],
	}
}

fn request_id(seed: u8) -> PendingRequestHash {
	PendingRequestId::from_entropy([seed; 32]).hash()
}

fn pending(seed: u8) -> PendingAuthorizationRequest {
	PendingAuthorizationRequest::open(
		request_id(seed),
		BrowserBinding::from_entropy([seed; 32]).hash(),
		RequestParameters {
			client_id: client("app-web"),
			redirect_uri: RedirectUri::restore("https://app.yimall.co/cb").unwrap(),
			state: Some(State::parse("xyz").unwrap()),
			nonce: Some(Nonce::parse("n-1").unwrap()),
			code_challenge: CodeChallenge::restore(CHALLENGE).unwrap(),
			scopes: scopes("openid profile offline_access"),
			resources: resources(),
			claims: claims(),
			prompt: PromptSet::parse("login consent").unwrap(),
			max_age: Some(MaxAge::new(u64::MAX)),
			acr_values: vec![Acr::Mfa, Acr::Pwd],
			login_hint: Some("ana@yimall.co".into()),
			id_token_hint_sub: Some(subject(SUB)),
		},
		at(0),
	)
}

fn code_hash(seed: u8) -> CodeHash {
	AuthorizationCodeValue::from_entropy([seed; 32]).hash()
}

fn code(seed: u8, client_id: &str, sub: &str, sid: &str) -> AuthorizationCode {
	let mut request = pending(seed);
	let mut data = request.data().clone();
	data.parameters.client_id = client(client_id);
	data.parameters.id_token_hint_sub = None;
	request = PendingAuthorizationRequest::restore(data).unwrap();
	request
		.record_authentication(authentication(sub, sid), at(0))
		.unwrap();
	request
		.issue_code(code_hash(seed), &scopes("openid offline_access"), at(0))
		.unwrap()
}

fn jti(raw: &str) -> Jti {
	Jti::parse(raw).unwrap()
}

fn user_token(id: &str, client_id: &str, sub: &str, sid: &str, issued: i64) -> AccessToken {
	AccessToken::issue(
		NewAccessToken {
			jti: jti(id),
			client_id: client(client_id),
			subject: TokenSubject::User(subject(sub)),
			scopes: scopes("openid"),
			audience: Audience::restore(vec!["https://api.yimall.co".into()]).unwrap(),
			origin: AccessTokenOrigin::AuthorizationCode {
				code: code_hash(1),
				family: Some(FamilyId::parse("fam-1").unwrap()),
			},
			authentication: Some(authentication(sub, sid)),
			claims: claims(),
			id_token_jti: Some(jti(&format!("{id}-id"))),
		},
		at(issued),
	)
}

fn machine_token(id: &str, client_id: &str, issued: i64) -> AccessToken {
	AccessToken::issue(
		NewAccessToken {
			jti: jti(id),
			client_id: client(client_id),
			subject: TokenSubject::Client(client(client_id)),
			scopes: scopes("api.read"),
			audience: Audience::restore(vec!["https://api.yimall.co".into()]).unwrap(),
			origin: AccessTokenOrigin::ClientCredentials,
			authentication: None,
			claims: RequestedClaims::default(),
			id_token_jti: None,
		},
		at(issued),
	)
}

fn refresh_hash(seed: u8) -> RefreshTokenHash {
	RefreshTokenValue::from_entropy([seed; 32]).hash()
}

fn family(id: &str, client_id: &str, sub: &str, sid: &str, token: u8) -> RefreshFamily {
	RefreshFamily::start(
		NewRefreshFamily {
			id: FamilyId::parse(id).unwrap(),
			client_id: client(client_id),
			scopes: scopes("openid offline_access"),
			resources: resources(),
			claims: claims(),
			authentication: authentication(sub, sid),
			code: code_hash(1),
			token: refresh_hash(token),
		},
		at(0),
	)
}

/// Storage keeps no events: what comes back is compared through its data.
fn drained(mut token: AccessToken) -> AccessToken {
	token.pull_events();
	token
}

fn revoked(events: Vec<TokenEvent>) -> Vec<RevokedToken> {
	events
		.into_iter()
		.filter_map(|event| match event {
			TokenEvent::Revoked(token) => Some(token),
			TokenEvent::Issued(_) => None,
		})
		.collect()
}

fn context() -> AuditContext {
	AuditContext {
		ip: Some("203.0.113.7".parse().unwrap()),
		correlation_id: Some("corr-1".into()),
	}
}

fn rejection(reason: RejectionReason, client_id: Option<&str>) -> AuditEvent {
	AuditEvent::new(
		AuditFact::Rejected {
			reason,
			client_id: client_id.map(str::to_owned),
		},
		at(1),
		&context(),
	)
}

// ---- Notices and sweep ------------------------------------------------------

/// The registry: the clients of the list; `down` fails for that one.
#[derive(Default)]
struct Registry {
	clients: Mutex<Vec<RegisteredClient>>,
	down: Mutex<Option<String>>,
}

#[async_trait]
impl ClientDirectory for Registry {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		if self.down.lock().unwrap().as_deref() == Some(client_id) {
			return Err(DomainError::unavailable("down"));
		}
		Ok(self
			.clients
			.lock()
			.unwrap()
			.iter()
			.find(|c| c.client_id.as_str() == client_id)
			.cloned())
	}

	async fn verify_secret(&self, _: &str, _: &str) -> Result<bool, DomainError> {
		Ok(false)
	}
}

impl Registry {
	fn set(&self, id: &str, state: ClientState, mark: Option<Timestamp>) {
		let mut clients = self.clients.lock().unwrap();
		clients.retain(|c| c.client_id.as_str() != id);
		clients.push(RegisteredClient {
			client_id: client(id),
			state,
			trust: ClientTrust::FirstParty,
			open_registration: false,
			tokens_invalid_before: mark,
			redirect_uris: Vec::new(),
			post_logout_redirect_uris: Vec::new(),
			grant_types: Vec::new(),
			scopes: scopes("openid"),
			auth_method: AuthMethod::SecretBasic,
			assertion_alg: None,
			keys: ClientKeys::None,
			id_token_alg: SigningAlg::Rs256,
			id_token_encryption: None,
			userinfo_alg: None,
			userinfo_encryption: None,
			request_object_alg: None,
		});
	}
}

fn notices(b: &Backend) -> RevocationNotices {
	RevocationNotices::new(Arc::clone(&b.uow), Arc::new(ManualClock::new(at(10))))
}

/// A code, a family and an access token of one client, user and session, all
/// born at `T0`; `seed` tells them apart.
async fn issued(b: &Backend, seed: u8, client_id: &str, sub: &str, sid: &str) {
	let mut tx = b.uow.begin().await.unwrap();
	tx.codes()
		.insert(&code(seed, client_id, sub, sid))
		.await
		.unwrap();
	tx.refresh_families()
		.insert(&family(&format!("f-{seed}"), client_id, sub, sid, seed))
		.await
		.unwrap();
	tx.access_tokens()
		.insert(&user_token(&format!("t-{seed}"), client_id, sub, sid, 0))
		.await
		.unwrap();
	tx.commit().await.unwrap();
}

/// The cause each of the three of `seed` was revoked with.
async fn causes(b: &Backend, seed: u8) -> [Option<RevocationCause>; 3] {
	let mut tx = b.uow.begin().await.unwrap();
	let code = tx.codes().find_for_update(&code_hash(seed)).await.unwrap();
	let family = tx
		.refresh_families()
		.find_for_update(&FamilyId::parse(&format!("f-{seed}")).unwrap())
		.await
		.unwrap();
	let token = tx
		.access_tokens()
		.find_for_update(&jti(&format!("t-{seed}")))
		.await
		.unwrap();
	[
		code.unwrap().data().revocation.map(|r| r.cause),
		family.unwrap().data().revocation.map(|r| r.cause),
		token.unwrap().data().revocation.map(|r| r.cause),
	]
}

fn all(cause: RevocationCause) -> [Option<RevocationCause>; 3] {
	[Some(cause); 3]
}

const UNTOUCHED: [Option<RevocationCause>; 3] = [None; 3];

// FR-098 to FR-104
async fn logout_requests_round_trip(b: &Backend) {
	let mut request = logout(1);
	let mut tx = b.uow.begin().await.unwrap();
	tx.logout_requests().insert(&request).await.unwrap();
	tx.commit().await.unwrap();
	let found = b
		.pending
		.open_logout(&request_id(1), at(599))
		.await
		.unwrap();
	assert_eq!(found, Some(request.clone()));
	assert!(
		b.pending
			.open_logout(&request_id(1), at(600))
			.await
			.unwrap()
			.is_none()
	);
	request.mark_done(at(1)).unwrap();
	request.complete(at(2)).unwrap();
	let mut tx = b.uow.begin().await.unwrap();
	tx.logout_requests().save(&request).await.unwrap();
	let stored = tx.logout_requests().find_for_update(&request_id(1)).await;
	assert_eq!(stored.unwrap(), Some(request));
	tx.commit().await.unwrap();
	assert!(
		b.pending
			.open_logout(&request_id(1), at(3))
			.await
			.unwrap()
			.is_none()
	);
}

fn logout(seed: u8) -> LogoutRequest {
	LogoutRequest::open(LogoutRequestData {
		id: request_id(seed),
		browser: BrowserBinding::from_entropy([seed; 32]).hash(),
		client_id: Some(client("app-web")),
		redirect_uri: Some(RedirectUri::restore("https://app.yimall.co/bye").unwrap()),
		state: Some(State::parse("st-1").unwrap()),
		sub: Some(subject(SUB)),
		logout_hint: Some("ana@yimall.co".into()),
		created_at: at(0),
		done_at: None,
		completed_at: None,
	})
}

// FR-102, FR-126, BR-015
async fn a_closed_session_revokes_only_what_it_issued(b: &Backend) {
	issued(b, 1, "app-web", SUB, "s-1").await;
	issued(b, 2, "app-otra", SUB, "s-1").await;
	issued(b, 3, "app-web", SUB, "s-2").await;
	let notices = notices(b);
	for _ in 0..2 {
		notices
			.session_ended(&session("s-1"), RevocationCause::PasswordChange)
			.await
			.unwrap();
	}
	assert_eq!(causes(b, 1).await, all(RevocationCause::PasswordChange));
	assert_eq!(causes(b, 2).await, all(RevocationCause::PasswordChange));
	assert_eq!(causes(b, 3).await, UNTOUCHED);
	// The repeat recorded nothing: one event for the one user.
	assert_eq!(b.audit_types().await, ["tokens_revoked_password_change"]);
	let published = b.outbox.pending().await.unwrap();
	assert_eq!(published.len(), 1);
	let payload = &published[0].message.payload;
	assert_eq!(payload["sub"], SUB);
	let mut clients: Vec<&str> = payload["client_ids"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| c.as_str().unwrap())
		.collect();
	clients.sort_unstable();
	assert_eq!(clients, ["app-otra", "app-web"]);
	assert_eq!(payload.get("account_state"), None);
}

// FR-107, FR-140, BR-014
async fn a_removed_account_revokes_its_tokens_once(b: &Backend) {
	issued(b, 1, "app-web", SUB, "s-1").await;
	issued(b, 2, "app-otra", SUB, "s-2").await;
	issued(b, 3, "app-web", OTHER_SUB, "s-3").await;
	let notices = notices(b);
	let revoked = notices
		.account_removed(&subject(SUB), AccountState::PendingDeletion)
		.await
		.unwrap();
	// Per pair: the family, the access token and its ID token.
	assert_eq!(revoked, 6);
	let cause = RevocationCause::AccountDeactivation(Some(AccountState::PendingDeletion));
	assert_eq!(causes(b, 1).await, all(cause));
	assert_eq!(causes(b, 2).await, all(cause));
	assert_eq!(causes(b, 3).await, UNTOUCHED);
	let published = b.outbox.pending().await.unwrap();
	assert_eq!(published.len(), 1);
	assert_eq!(published[0].message.payload["account_state"], "en borrado");
	let again = notices
		.account_removed(&subject(SUB), AccountState::PendingDeletion)
		.await
		.unwrap();
	assert_eq!(again, 0);
	assert_eq!(b.outbox.pending().await.unwrap().len(), 1);
}

// FR-136
async fn a_revoked_grant_reaches_only_its_pair(b: &Backend) {
	issued(b, 1, "app-web", SUB, "s-1").await;
	issued(b, 2, "app-otra", SUB, "s-1").await;
	issued(b, 3, "app-web", OTHER_SUB, "s-3").await;
	let notices = notices(b);
	let pair = (subject(SUB), client("app-web"));
	assert_eq!(notices.grant_revoked(&pair.0, &pair.1).await.unwrap(), 3);
	assert_eq!(causes(b, 1).await, all(RevocationCause::GrantRevocation));
	assert_eq!(causes(b, 2).await, UNTOUCHED);
	assert_eq!(causes(b, 3).await, UNTOUCHED);
	assert_eq!(notices.grant_revoked(&pair.0, &pair.1).await.unwrap(), 0);
	assert_eq!(b.audit_types().await, ["tokens_revoked_grant_revocation"]);
}

// FR-106, BR-012, decision D-05
async fn the_sweep_revokes_what_a_suspension_reached(b: &Backend) {
	issued(b, 1, "app-web", SUB, "s-1").await;
	issued(b, 2, "app-otra", SUB, "s-1").await;
	issued(b, 3, "svc", OTHER_SUB, "s-3").await;
	let mut tx = b.uow.begin().await.unwrap();
	// After the suspension mark of `app-web`, once reactivated.
	tx.access_tokens()
		.insert(&user_token("t-new", "app-web", SUB, "s-9", 6))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let registry = Arc::new(Registry::default());
	// Reactivated: the mark still counts.
	registry.set("app-web", ClientState::Active, Some(at(5)));
	registry.set("app-otra", ClientState::Active, None);
	registry.set("svc", ClientState::Suspended, Some(at(5)));
	*registry.down.lock().unwrap() = Some("svc".to_owned());
	let sweep = SuspensionSweep::new(
		Arc::clone(&b.tokens),
		registry.clone(),
		Arc::clone(&b.uow),
		Arc::new(ManualClock::new(at(10))),
	);
	// One client that cannot be read does not stop the others.
	let report = sweep.run().await.unwrap();
	assert_eq!(
		report,
		SweepReport {
			revoked: 3,
			failed: 1
		}
	);
	assert_eq!(causes(b, 1).await, all(RevocationCause::ClientSuspension));
	assert_eq!(causes(b, 2).await, UNTOUCHED);
	assert_eq!(causes(b, 3).await, UNTOUCHED);
	let newer = b.tokens.access_token(&jti("t-new")).await.unwrap().unwrap();
	assert!(newer.data().revocation.is_none());

	*registry.down.lock().unwrap() = None;
	assert_eq!(sweep.run().await.unwrap().revoked, 3);
	assert_eq!(causes(b, 3).await, all(RevocationCause::ClientSuspension));
	// Nothing left: no more events.
	assert_eq!(sweep.run().await.unwrap(), SweepReport::default());
	assert_eq!(
		b.audit_types().await,
		[
			"tokens_revoked_client_suspension",
			"tokens_revoked_client_suspension"
		]
	);
}

// The periodic task runs the sweep and the purge, and stops when told to
#[tokio::test(flavor = "multi_thread")]
async fn the_maintenance_sweeps_and_purges() {
	let b = Backend::memory();
	issued(&b, 1, "app-web", SUB, "s-1").await;
	let mut tx = b.uow.begin().await.unwrap();
	tx.logout_requests().insert(&logout(9)).await.unwrap();
	tx.commit().await.unwrap();
	let registry = Arc::new(Registry::default());
	registry.set("app-web", ClientState::Suspended, Some(at(5)));
	let clock = Arc::new(ManualClock::new(at(10)));
	let sweep = SuspensionSweep::new(
		Arc::clone(&b.tokens),
		registry,
		Arc::clone(&b.uow),
		clock.clone(),
	);
	let task = spawn_authorization_maintenance(
		sweep,
		Arc::clone(&b.housekeeping),
		clock.clone(),
		Duration::from_millis(10),
	);
	clock.advance_secs(590);
	let purged = async {
		loop {
			let report = b.tokens.clients_with_active_tokens(at(10)).await.unwrap();
			let mut tx = b.uow.begin().await.unwrap();
			let request = tx.logout_requests().find_for_update(&request_id(9)).await;
			if report.is_empty() && request.unwrap().is_none() {
				break;
			}
			drop(tx);
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	};
	tokio::time::timeout(Duration::from_secs(5), purged)
		.await
		.expect("swept and purged");
	// The expired code is purged; the token record stays, revoked (BR-023).
	let token = b.tokens.access_token(&jti("t-1")).await.unwrap().unwrap();
	assert_eq!(
		token.data().revocation.map(|r| r.cause),
		Some(RevocationCause::ClientSuspension)
	);
	tokio::time::timeout(Duration::from_secs(5), task.shutdown())
		.await
		.expect("stops");
}

// ---- Contract ---------------------------------------------------------------

async fn pending_requests_round_trip(b: &Backend) {
	let mut request = pending(1);
	let mut tx = b.uow.begin().await.unwrap();
	tx.pending_requests().insert(&request).await.unwrap();
	assert!(matches!(
		tx.pending_requests().insert(&request).await,
		Err(DomainError::Conflict { .. })
	));
	assert!(matches!(
		tx.pending_requests().save(&pending(2)).await,
		Err(DomainError::NotFound { .. })
	));
	tx.commit().await.unwrap();

	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.pending_requests();
	assert_eq!(
		repo.find_for_update(&request_id(1)).await.unwrap(),
		Some(request.clone())
	);
	assert_eq!(repo.find_for_update(&request_id(2)).await.unwrap(), None);
	request
		.record_authentication(authentication(SUB, "s-1"), at(1))
		.unwrap();
	repo.save(&request).await.unwrap();
	assert_eq!(
		repo.find_for_update(&request_id(1)).await.unwrap(),
		Some(request.clone())
	);
	for outcome in [
		NoUserOutcome::Cancelled,
		NoUserOutcome::LoginRequired,
		NoUserOutcome::AccountSelectionRequired,
		NoUserOutcome::InteractionRequired,
	] {
		request.record_no_user(outcome, at(1)).unwrap();
		repo.save(&request).await.unwrap();
		assert_eq!(
			repo.find_for_update(&request_id(1)).await.unwrap(),
			Some(request.clone())
		);
	}
	tx.commit().await.unwrap();

	// open, expired and completed
	let open = b.pending.open_request(&request_id(1), at(599)).await;
	assert_eq!(open.unwrap(), Some(request.clone()));
	let expired = b.pending.open_request(&request_id(1), at(600)).await;
	assert_eq!(expired.unwrap(), None);
	request.complete(at(2)).unwrap();
	let mut tx = b.uow.begin().await.unwrap();
	tx.pending_requests().save(&request).await.unwrap();
	tx.commit().await.unwrap();
	let completed = b.pending.open_request(&request_id(1), at(3)).await;
	assert_eq!(completed.unwrap(), None);
}

async fn codes_round_trip_and_are_found_by_scope(b: &Backend) {
	let mut first = code(1, "app-web", SUB, "s-1");
	let second = code(2, "app-movil", OTHER_SUB, "s-2");
	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.codes();
	repo.insert(&first).await.unwrap();
	repo.insert(&second).await.unwrap();
	assert!(repo.insert(&second).await.is_err());
	assert_eq!(
		repo.find_for_update(&code_hash(1)).await.unwrap(),
		Some(first.clone())
	);
	assert_eq!(repo.find_for_update(&code_hash(9)).await.unwrap(), None);
	for scope in [
		RevocationScope::Client(client("app-web")),
		RevocationScope::User(subject(SUB)),
		RevocationScope::Session(session("s-1")),
		RevocationScope::Code(code_hash(1)),
		RevocationScope::Grant {
			sub: subject(SUB),
			client_id: client("app-web"),
		},
	] {
		let found = repo
			.find_redeemable_for_update(&scope, at(1))
			.await
			.unwrap();
		assert_eq!(found, std::slice::from_ref(&first), "{scope:?}");
		let late = repo.find_redeemable_for_update(&scope, at(60)).await;
		assert!(late.unwrap().is_empty());
	}
	for scope in [
		RevocationScope::Family(FamilyId::parse("fam-1").unwrap()),
		RevocationScope::Grant {
			sub: subject(SUB),
			client_id: client("app-movil"),
		},
	] {
		let found = repo
			.find_redeemable_for_update(&scope, at(1))
			.await
			.unwrap();
		assert!(found.is_empty(), "{scope:?}");
	}

	first
		.redeem(
			&client("app-web"),
			"https://app.yimall.co/cb",
			&CodeVerifier::parse(VERIFIER).unwrap(),
			None,
			at(1),
		)
		.unwrap();
	repo.save(&first).await.unwrap();
	let mut revoked = second.clone();
	let cause = RevocationCause::AccountDeactivation(Some(AccountState::PendingDeletion));
	assert!(revoked.revoke(cause, at(1)));
	repo.save(&revoked).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.codes();
	assert_eq!(
		repo.find_for_update(&code_hash(1)).await.unwrap(),
		Some(first)
	);
	assert_eq!(
		repo.find_for_update(&code_hash(2)).await.unwrap(),
		Some(revoked)
	);
	let left = repo
		.find_redeemable_for_update(&RevocationScope::User(subject(SUB)), at(1))
		.await;
	assert!(left.unwrap().is_empty());
}

async fn access_tokens_round_trip_and_are_revoked_by_scope(b: &Backend) {
	let user = user_token("t-user", "app-web", SUB, "s-1", 0);
	let machine = machine_token("t-machine", "svc", 0);
	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.access_tokens();
	repo.insert(&user).await.unwrap();
	repo.insert(&machine).await.unwrap();
	assert!(repo.insert(&user).await.is_err());
	assert_eq!(
		repo.find_for_update(&jti("t-user")).await.unwrap(),
		Some(drained(user.clone()))
	);
	assert_eq!(repo.find_for_update(&jti("none")).await.unwrap(), None);
	for scope in [
		RevocationScope::Client(client("app-web")),
		RevocationScope::User(subject(SUB)),
		RevocationScope::Session(session("s-1")),
		RevocationScope::Code(code_hash(1)),
		RevocationScope::Family(FamilyId::parse("fam-1").unwrap()),
		RevocationScope::Grant {
			sub: subject(SUB),
			client_id: client("app-web"),
		},
	] {
		let found = repo.find_active_for_update(&scope, at(1)).await.unwrap();
		assert_eq!(found, [drained(user.clone())], "{scope:?}");
		let late = repo.find_active_for_update(&scope, at(900)).await;
		assert!(late.unwrap().is_empty());
	}
	let by_client = RevocationScope::Client(client("svc"));
	assert_eq!(
		repo.find_active_for_update(&by_client, at(1))
			.await
			.unwrap(),
		[drained(machine.clone())]
	);
	let mut revoked = drained(user);
	let cause = RevocationCause::AccountDeactivation(Some(AccountState::Deleted));
	assert!(revoked.revoke(cause, at(1)));
	repo.save(&revoked).await.unwrap();
	revoked.pull_events();
	tx.commit().await.unwrap();

	assert_eq!(
		b.tokens.access_token(&jti("t-user")).await.unwrap(),
		Some(revoked)
	);
	assert_eq!(
		b.tokens.access_token(&jti("t-machine")).await.unwrap(),
		Some(drained(machine))
	);
	assert_eq!(b.tokens.access_token(&jti("none")).await.unwrap(), None);
}

async fn refresh_families_rotate_and_keep_the_rotated_hashes(b: &Backend) {
	let mut stored = family("fam-1", "app-web", SUB, "s-1", 10);
	stored.pull_events();
	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.refresh_families();
	repo.insert(&stored).await.unwrap();
	assert!(repo.insert(&stored).await.is_err());
	assert_eq!(
		repo.find_for_update(&stored.data().family.id)
			.await
			.unwrap(),
		Some(stored.clone())
	);
	stored
		.rotate(
			&refresh_hash(10),
			&client("app-web"),
			None,
			refresh_hash(11),
			None,
			at(1),
		)
		.unwrap();
	repo.save(&stored).await.unwrap();
	stored.pull_events();
	tx.commit().await.unwrap();

	let mut tx = b.uow.begin().await.unwrap();
	let repo = tx.refresh_families();
	for hash in [refresh_hash(10), refresh_hash(11)] {
		let found = repo.find_by_token_for_update(&hash).await.unwrap();
		assert_eq!(found, Some(stored.clone()));
		let read = b.tokens.family_of_token(&hash).await.unwrap();
		assert_eq!(read, Some(stored.clone()));
	}
	let unknown = repo.find_by_token_for_update(&refresh_hash(99)).await;
	assert_eq!(unknown.unwrap(), None);
	for scope in [
		RevocationScope::Client(client("app-web")),
		RevocationScope::User(subject(SUB)),
		RevocationScope::Session(session("s-1")),
		RevocationScope::Code(code_hash(1)),
		RevocationScope::Family(FamilyId::parse("fam-1").unwrap()),
	] {
		let found = repo.find_active_for_update(&scope, at(2)).await.unwrap();
		assert_eq!(found, std::slice::from_ref(&stored), "{scope:?}");
	}
	assert!(stored.revoke(RevocationCause::Logout, at(2)));
	repo.save(&stored).await.unwrap();
	stored.pull_events();
	let left = repo
		.find_active_for_update(&RevocationScope::User(subject(SUB)), at(3))
		.await;
	assert!(left.unwrap().is_empty());
	tx.commit().await.unwrap();
	assert_eq!(
		b.tokens.family_of_token(&refresh_hash(11)).await.unwrap(),
		Some(stored)
	);
}

async fn a_client_assertion_is_used_once_until_it_expires(b: &Backend) {
	let assertion = UsedAssertion::new(client("svc"), "j\u{0}-1", at(60)).unwrap();
	let other = UsedAssertion::new(client("svc-2"), "j\u{0}-1", at(60)).unwrap();
	let mut tx = b.uow.begin().await.unwrap();
	let seen = tx.used_assertions();
	assert!(seen.record_if_new(&assertion, at(0)).await.unwrap());
	assert!(seen.record_if_new(&other, at(0)).await.unwrap());
	tx.commit().await.unwrap();
	let mut tx = b.uow.begin().await.unwrap();
	let seen = tx.used_assertions();
	assert!(!seen.record_if_new(&assertion, at(59)).await.unwrap());
	assert!(seen.record_if_new(&assertion, at(60)).await.unwrap());
}

async fn failed_attempts_block_the_pair(b: &Backend) {
	// the received `client_id` is whatever the request claimed
	let key = AttemptKey::new("bad\u{0}client", "203.0.113.7".parse().unwrap());
	for _ in 0..MAX_FAILURES {
		let mut tx = b.uow.begin().await.unwrap();
		let mut attempts = tx.token_attempts().find_for_update(&key).await.unwrap();
		assert_eq!(attempts.key(), &key);
		attempts.record_failure(at(0));
		tx.token_attempts().save(&attempts).await.unwrap();
		tx.commit().await.unwrap();
	}
	let blocked = b.attempts.retry_after(&key, at(1)).await.unwrap();
	assert_eq!(blocked, Some(BLOCK_SECS));
	let over = b.attempts.retry_after(&key, at(BLOCK_SECS)).await.unwrap();
	assert_eq!(over, None);
	let other = AttemptKey::new("app-web", "2001:db8::1".parse().unwrap());
	assert_eq!(b.attempts.retry_after(&other, at(1)).await.unwrap(), None);
}

async fn active_tokens_are_listed_newest_first_and_paged(b: &Backend) {
	let mut tx = b.uow.begin().await.unwrap();
	for n in 0..99 {
		let token = user_token(&format!("t-{n:03}"), "app-web", SUB, "s-1", 0);
		tx.access_tokens().insert(&token).await.unwrap();
	}
	// upper and lower case sort by bytes in both backends
	let newest = user_token("t-new", "app-movil", SUB, "s-1", 5);
	tx.access_tokens().insert(&newest).await.unwrap();
	for (id, token) in [("B-fam", 1), ("a-fam", 2)] {
		let started = family(id, "app-web", SUB, "s-1", token);
		tx.refresh_families().insert(&started).await.unwrap();
	}
	let mut gone = user_token("t-gone", "app-gone", SUB, "s-1", 0);
	gone.revoke(RevocationCause::Administrator, at(1));
	tx.access_tokens().insert(&gone).await.unwrap();
	let machine = machine_token("t-machine", "svc", 1);
	tx.access_tokens().insert(&machine).await.unwrap();
	tx.commit().await.unwrap();

	let by_user = TokenFilter::User(subject(SUB));
	let first = b.tokens.active_tokens(&by_user, 1, at(10)).await.unwrap();
	let second = b.tokens.active_tokens(&by_user, 2, at(10)).await.unwrap();
	let third = b.tokens.active_tokens(&by_user, 3, at(10)).await.unwrap();
	assert_eq!(
		(first.items.len(), second.items.len(), third.items.len()),
		(100, 2, 0)
	);
	assert_eq!((first.total, third.total), (102, 102));
	let head: Vec<&str> = first.items[..4]
		.iter()
		.map(|t| t.identifier.as_str())
		.collect();
	assert_eq!(head, ["t-new", "B-fam", "a-fam", "t-000"]);
	assert_eq!(first.items[1].kind, TokenKind::Refresh);
	assert_eq!(first.items[1].sub, SUB);
	assert_eq!(first.items[0].kind, TokenKind::Access);
	assert_eq!(first.items[0].audience, ["https://api.yimall.co"]);
	assert_eq!(first.items[0].expires_at, at(905));

	let by_client = TokenFilter::Client(client("svc"));
	let own = b.tokens.active_tokens(&by_client, 1, at(10)).await.unwrap();
	assert_eq!(own.total, 1);
	assert_eq!(own.items[0].sub, "svc");

	assert_eq!(
		b.tokens
			.active_client_ids(&subject(SUB), at(10))
			.await
			.unwrap(),
		[client("app-movil"), client("app-web")]
	);
	assert_eq!(
		b.tokens.clients_with_active_tokens(at(10)).await.unwrap(),
		[client("app-movil"), client("app-web"), client("svc")]
	);
	// only the families are still alive
	assert_eq!(
		b.tokens.clients_with_active_tokens(at(2000)).await.unwrap(),
		[client("app-web")]
	);
}

async fn outbox_payloads_of_rejections_and_account_state(b: &Backend) {
	let mut token = user_token("t-1", "app-web", SUB, "s-1", 0);
	token.pull_events();
	token.revoke(
		RevocationCause::AccountDeactivation(Some(AccountState::Deactivated)),
		at(1),
	);
	let mut events = AuditEvent::revocations(revoked(token.pull_events()), &context());
	events.push(rejection(RejectionReason::CodeReuse, Some("app-web")));
	events.push(rejection(RejectionReason::PkceFailed, Some("bad\u{0}id")));
	events.push(rejection(RejectionReason::ClientAuthenticationFailed, None));
	events.push(AuditEvent::new(
		AuditFact::AdministratorOperation {
			administrator: "admin-1".into(),
			operation: AdminOperation::Query,
			filter: TokenFilter::Client(client("app-web")),
		},
		at(1),
		&context(),
	));
	let mut tx = b.uow.begin().await.unwrap();
	for event in &events {
		record(tx.as_mut(), event).await.unwrap();
	}
	tx.commit().await.unwrap();

	assert_eq!(
		b.audit_types().await,
		[
			"tokens_revoked_account_deactivation",
			"code_reuse",
			"pkce_failed",
			"client_authentication_failed",
			"admin_tokens_queried",
		]
	);
	let pending: Vec<PendingMessage> = b.outbox.pending().await.unwrap();
	assert_eq!(pending.len(), 4);
	let revocation = &pending[0].message;
	assert_eq!(revocation.aggregate_type, "subject");
	assert_eq!(revocation.payload["account_state"], "desactivada");
	assert_eq!(revocation.payload["sub"], SUB);
	assert_eq!(revocation.payload["correlation_id"], "corr-1");
	assert_eq!(revocation.schema_version, 1);
	assert_eq!(pending[1].message.event_type, "code_reuse");
	assert_eq!(pending[1].message.payload["client_id"], "app-web");
	assert_eq!(pending[1].message.payload["ip"], "203.0.113.7");
	assert_eq!(pending[2].message.aggregate_id, "unknown");
	assert!(pending[2].message.payload.get("client_id").is_none());

	// the relay claims the head of each aggregate and removes what it delivers
	let types = vec!["code_reuse".to_owned()];
	let mut batch = b.outbox.begin_batch(&types, &[], 10).await.unwrap();
	assert_eq!(batch.messages().len(), 1);
	let id = batch.messages()[0].message.event_id.clone();
	batch.confirm(&id, "audit", at(2)).await.unwrap();
	batch.remove(&id).await.unwrap();
	batch.commit().await.unwrap();
	assert_eq!(b.outbox.pending().await.unwrap().len(), 3);

	let types = vec!["pkce_failed".to_owned()];
	let mut batch = b.outbox.begin_batch(&types, &[], 10).await.unwrap();
	let id = batch.messages()[0].message.event_id.clone();
	batch
		.set_aside(&id, "audit", "poison", at(2))
		.await
		.unwrap();
	batch.commit().await.unwrap();
	assert_eq!(b.outbox.failed().await.unwrap()[0].reason, "poison");
	assert_eq!(b.outbox.pending().await.unwrap()[1].resolved, ["audit"]);
}

async fn dropped_and_failed_transactions_save_nothing(b: &Backend) {
	for fail in [false, true] {
		if fail {
			b.break_next_commit().await;
		}
		let mut tx = b.uow.begin().await.unwrap();
		tx.access_tokens()
			.insert(&machine_token("t-1", "svc", 0))
			.await
			.unwrap();
		let event = rejection(RejectionReason::RateLimited, Some("svc"));
		record(tx.as_mut(), &event).await.unwrap();
		if fail {
			assert!(matches!(
				tx.commit().await,
				Err(DomainError::Unavailable { .. })
			));
		} else {
			drop(tx);
		}
		assert_eq!(b.tokens.access_token(&jti("t-1")).await.unwrap(), None);
		assert!(b.audit_types().await.is_empty());
		assert!(b.outbox.pending().await.unwrap().is_empty());
	}
}

/// ADR-002: reads never wait for the writers that hold row locks.
async fn queries_do_not_wait_for_an_open_transaction(b: &Backend) {
	let mut tx = b.uow.begin().await.unwrap();
	tx.access_tokens()
		.insert(&machine_token("t-1", "svc", 0))
		.await
		.unwrap();
	tx.pending_requests().insert(&pending(1)).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = b.uow.begin().await.unwrap();
	tx.access_tokens()
		.find_for_update(&jti("t-1"))
		.await
		.unwrap();
	tx.pending_requests()
		.find_for_update(&request_id(1))
		.await
		.unwrap();
	let reads = async {
		let token = b.tokens.access_token(&jti("t-1")).await.unwrap();
		let request = b.pending.open_request(&request_id(1), at(1)).await;
		(token.is_some(), request.unwrap().is_some())
	};
	let read = tokio::time::timeout(Duration::from_secs(5), reads).await;
	assert_eq!(read.expect("reads must not block"), (true, true));
}

async fn the_purge_removes_only_what_has_no_value(b: &Backend) {
	let mut redeemed = code(1, "app-web", SUB, "s-1");
	redeemed
		.redeem(
			&client("app-web"),
			"https://app.yimall.co/cb",
			&CodeVerifier::parse(VERIFIER).unwrap(),
			None,
			at(1),
		)
		.unwrap();
	let key = |name: &str| AttemptKey::new(name, "203.0.113.7".parse().unwrap());
	let mut tx = b.uow.begin().await.unwrap();
	tx.pending_requests().insert(&pending(1)).await.unwrap();
	tx.codes().insert(&redeemed).await.unwrap();
	tx.codes()
		.insert(&code(2, "app-web", SUB, "s-1"))
		.await
		.unwrap();
	tx.access_tokens()
		.insert(&machine_token("t-1", "svc", 0))
		.await
		.unwrap();
	for (name, expires) in [("a", 60), ("b", 5000)] {
		let assertion = UsedAssertion::new(client(name), "j", at(expires)).unwrap();
		tx.used_assertions()
			.record_if_new(&assertion, at(0))
			.await
			.unwrap();
	}
	for (name, failed_at) in [("old", 0), ("recent", 900)] {
		let mut attempts = TokenAttempts::new(key(name));
		attempts.record_failure(at(failed_at));
		tx.token_attempts().save(&attempts).await.unwrap();
	}
	tx.logout_requests().insert(&logout(9)).await.unwrap();
	tx.commit().await.unwrap();

	let report = b.housekeeping.purge_expired(at(1000)).await.unwrap();
	assert_eq!(
		report,
		PurgeReport {
			pending_requests: 2,
			unredeemed_codes: 1,
			used_assertions: 1,
			token_attempts: 1,
		}
	);
	// BR-023: token records stay; a redeemed code still reveals reuse
	assert!(b.tokens.access_token(&jti("t-1")).await.unwrap().is_some());
	let mut tx = b.uow.begin().await.unwrap();
	let kept = tx.codes().find_for_update(&code_hash(1)).await.unwrap();
	assert_eq!(kept, Some(redeemed));
	drop(tx);
	let again = b.housekeeping.purge_expired(at(1000)).await.unwrap();
	assert_eq!(again, PurgeReport::default());
}

/// FR-059: one of two simultaneous exchanges wins; the other one is reuse and
/// its revocation reaches the tokens of the winner.
async fn one_of_two_simultaneous_exchanges_wins(b: &Backend) {
	let mut tx = b.uow.begin().await.unwrap();
	tx.codes()
		.insert(&code(1, "app-web", SUB, "s-1"))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let barrier = Arc::new(Barrier::new(2));
	let exchange = |n: u8| {
		let (uow, barrier) = (Arc::clone(&b.uow), Arc::clone(&barrier));
		tokio::spawn(async move {
			barrier.wait().await;
			let mut tx = uow.begin().await.unwrap();
			let mut found = tx
				.codes()
				.find_for_update(&code_hash(1))
				.await
				.unwrap()
				.unwrap();
			let result = found.redeem(
				&client("app-web"),
				"https://app.yimall.co/cb",
				&CodeVerifier::parse(VERIFIER).unwrap(),
				None,
				at(1),
			);
			match result {
				Ok(()) => {
					tokio::time::sleep(Duration::from_millis(100)).await;
					tx.codes().save(&found).await.unwrap();
					let token = user_token(&format!("t-{n}"), "app-web", SUB, "s-1", 1);
					tx.access_tokens().insert(&token).await.unwrap();
				}
				Err(RedemptionError::Reused) => {
					let scope = RevocationScope::Code(code_hash(1));
					let tokens = tx
						.access_tokens()
						.find_active_for_update(&scope, at(1))
						.await
						.unwrap();
					assert_eq!(tokens.len(), 1);
					for mut token in tokens {
						token.revoke(RevocationCause::CodeReuse, at(1));
						tx.access_tokens().save(&token).await.unwrap();
					}
				}
				Err(other) => panic!("{other:?}"),
			}
			tx.commit().await.unwrap();
			result.is_ok()
		})
	};
	let (one, two) = tokio::join!(exchange(1), exchange(2));
	assert_ne!(one.unwrap(), two.unwrap());
}

/// FR-063, FR-064: one of two simultaneous refreshes rotates; the other one is
/// reuse and revokes the family.
async fn one_of_two_simultaneous_refreshes_rotates(b: &Backend) {
	let mut tx = b.uow.begin().await.unwrap();
	tx.refresh_families()
		.insert(&family("fam-1", "app-web", SUB, "s-1", 10))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let barrier = Arc::new(Barrier::new(2));
	let refresh = |n: u8| {
		let (uow, barrier) = (Arc::clone(&b.uow), Arc::clone(&barrier));
		tokio::spawn(async move {
			barrier.wait().await;
			let mut tx = uow.begin().await.unwrap();
			let mut found = tx
				.refresh_families()
				.find_by_token_for_update(&refresh_hash(10))
				.await
				.unwrap()
				.unwrap();
			let result = found.rotate(
				&refresh_hash(10),
				&client("app-web"),
				None,
				refresh_hash(20 + n),
				None,
				at(1),
			);
			match &result {
				Ok(_) => tokio::time::sleep(Duration::from_millis(100)).await,
				Err(RefreshError::Reused) => {
					assert!(found.revoke(RevocationCause::RefreshTokenReuse, at(1)));
				}
				Err(other) => panic!("{other:?}"),
			}
			tx.refresh_families().save(&found).await.unwrap();
			tx.commit().await.unwrap();
			result.is_ok()
		})
	};
	let (one, two) = tokio::join!(refresh(1), refresh(2));
	assert_ne!(one.unwrap(), two.unwrap());
	let family = b
		.tokens
		.family_of_token(&refresh_hash(10))
		.await
		.unwrap()
		.unwrap();
	assert!(!family.is_active(at(2), None));
}

async fn simultaneous_failures_are_all_counted(b: &Backend) {
	let key = AttemptKey::new("svc", "203.0.113.7".parse().unwrap());
	let tasks: Vec<_> = (0..MAX_FAILURES)
		.map(|_| {
			let (uow, key) = (Arc::clone(&b.uow), key.clone());
			tokio::spawn(async move {
				let mut tx = uow.begin().await.unwrap();
				let mut attempts = tx.token_attempts().find_for_update(&key).await.unwrap();
				attempts.record_failure(at(0));
				tx.token_attempts().save(&attempts).await.unwrap();
				tx.commit().await.unwrap();
			})
		})
		.collect();
	for task in tasks {
		task.await.unwrap();
	}
	let blocked = b.attempts.retry_after(&key, at(1)).await.unwrap();
	assert_eq!(blocked, Some(BLOCK_SECS));
}

async fn a_simultaneous_assertion_is_accepted_once(b: &Backend) {
	let barrier = Arc::new(Barrier::new(4));
	let tasks: Vec<_> = (0..4)
		.map(|_| {
			let (uow, barrier) = (Arc::clone(&b.uow), Arc::clone(&barrier));
			tokio::spawn(async move {
				barrier.wait().await;
				let assertion = UsedAssertion::new(client("svc"), "j", at(60)).unwrap();
				let mut tx = uow.begin().await.unwrap();
				let new = tx
					.used_assertions()
					.record_if_new(&assertion, at(0))
					.await
					.unwrap();
				tx.commit().await.unwrap();
				new
			})
		})
		.collect();
	let mut accepted = 0;
	for task in tasks {
		accepted += u32::from(task.await.unwrap());
	}
	assert_eq!(accepted, 1);
}

macro_rules! contract_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					super::$name(&Backend::memory()).await;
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
					super::$name(&backend).await;
				}
			)+
		}
	};
}

contract_tests!(
	pending_requests_round_trip,
	codes_round_trip_and_are_found_by_scope,
	access_tokens_round_trip_and_are_revoked_by_scope,
	refresh_families_rotate_and_keep_the_rotated_hashes,
	a_client_assertion_is_used_once_until_it_expires,
	failed_attempts_block_the_pair,
	active_tokens_are_listed_newest_first_and_paged,
	outbox_payloads_of_rejections_and_account_state,
	dropped_and_failed_transactions_save_nothing,
	queries_do_not_wait_for_an_open_transaction,
	the_purge_removes_only_what_has_no_value,
	one_of_two_simultaneous_exchanges_wins,
	one_of_two_simultaneous_refreshes_rotates,
	simultaneous_failures_are_all_counted,
	a_simultaneous_assertion_is_accepted_once,
	logout_requests_round_trip,
	a_closed_session_revokes_only_what_it_issued,
	a_removed_account_revokes_its_tokens_once,
	a_revoked_grant_reaches_only_its_pair,
	the_sweep_revokes_what_a_suspension_reached,
);

// ---- PostgreSQL only --------------------------------------------------------

mod postgres_only {
	use super::*;

	const TABLES: [&str; 12] = [
		"pending_requests",
		"logout_requests",
		"authorization_codes",
		"access_tokens",
		"refresh_families",
		"refresh_tokens",
		"used_assertions",
		"token_attempts",
		"audit_events",
		"outbox",
		"outbox_confirmations",
		"outbox_failed_events",
	];

	// ADR-002, ADR-004
	#[tokio::test(flavor = "multi_thread")]
	async fn everything_lives_in_the_context_schema() {
		assert_eq!(SCHEMA, "idp_authorization");
		let Some(pg) = PgSchema::create("everything_lives_in_the_context_schema").await else {
			return;
		};
		// two starts at once, and a third one later
		let (one, two) = tokio::join!(migrate(&pg.pool), migrate(&pg.pool));
		one.unwrap();
		two.unwrap();
		migrate(&pg.pool).await.unwrap();
		let name = &pg.name;
		let history = format!("SELECT count(*) FROM {name}.seaql_migrations");
		assert_eq!(
			pg.count(&history).await,
			i64::try_from(migration_count()).unwrap()
		);
		let tables = format!("SELECT count(*) FROM pg_tables WHERE schemaname = '{name}'");
		assert_eq!(
			pg.count(&tables).await,
			i64::try_from(TABLES.len()).unwrap() + 1
		);
		for table in TABLES {
			let public = format!(
				"SELECT count(*) FROM pg_tables WHERE schemaname = 'public' AND tablename = '{table}'"
			);
			assert_eq!(pg.count(&public).await, 0, "{table}");
		}
		let leaving = format!(
			"SELECT count(*) FROM pg_constraint c \
			 JOIN pg_class a ON a.oid = c.conrelid JOIN pg_class b ON b.oid = c.confrelid \
			 WHERE c.contype = 'f' AND a.relnamespace = '{name}'::regnamespace \
			 AND b.relnamespace <> a.relnamespace"
		);
		assert_eq!(pg.count(&leaving).await, 0);
	}

	// The schema name is interpolated at start-up, and errors never echo the
	// URL. No database needed.
	#[tokio::test]
	async fn unsafe_schema_names_and_urls_are_refused() {
		let settings = PoolSettings {
			max_size: 1,
			connection_timeout: Duration::from_millis(300),
		};
		let url = "postgres://idp:s3cr3t@127.0.0.1:1/idp";
		for (url, schema) in [
			(url, "public"),
			(url, "a\"; DROP SCHEMA x; --"),
			("not a url s3cr3t", SCHEMA),
			(url, SCHEMA),
		] {
			let error = connect_pool_in_schema(url, schema, settings)
				.await
				.err()
				.expect("refused");
			assert!(!format!("{error} {error:?}").contains("s3cr3t"), "{error}");
		}
	}

	// Decision D-13: a bulk revocation waits for the issuances in flight, and
	// issuances do not wait for each other.
	#[tokio::test(flavor = "multi_thread")]
	async fn a_revocation_waits_for_the_issuance_in_flight() {
		let Some(b) = Backend::postgres("a_revocation_waits_for_the_issuance_in_flight").await
		else {
			return;
		};
		let (app, sub_id) = (client("app-web"), subject(SUB));
		let sid = SessionId::parse("s-1").unwrap();
		for scope in [
			RevocationScope::Client(app.clone()),
			RevocationScope::User(sub_id.clone()),
			RevocationScope::Session(sid.clone()),
		] {
			let mut issuing = b.uow.begin().await.unwrap();
			issuing
				.lock_issuance(&app, Some(&sub_id), Some(&sid))
				.await
				.unwrap();
			let mut other = b.uow.begin().await.unwrap();
			other
				.lock_issuance(&app, Some(&sub_id), Some(&sid))
				.await
				.unwrap();
			drop(other);
			let mut revoking = b.uow.begin().await.unwrap();
			let blocked =
				tokio::time::timeout(Duration::from_millis(300), revoking.lock_revocation(&scope))
					.await;
			assert!(blocked.is_err(), "{scope:?}");
			drop(revoking);
			issuing.commit().await.unwrap();
			let mut revoking = b.uow.begin().await.unwrap();
			tokio::time::timeout(Duration::from_secs(5), revoking.lock_revocation(&scope))
				.await
				.expect("free after the commit")
				.unwrap();
		}
	}

	// FR-043: the issuance of a code is audited locally.
	#[tokio::test(flavor = "multi_thread")]
	async fn the_issuance_of_a_code_is_audited() {
		let Some(b) = Backend::postgres("the_issuance_of_a_code_is_audited").await else {
			return;
		};
		let event = AuditEvent::new(
			AuditFact::CodeIssued {
				client_id: client("app-web"),
				sub: subject(SUB),
				scopes: ScopeSet::parse("openid").unwrap(),
				audience: vec!["https://api.yimall.co".into()],
			},
			at(1),
			&context(),
		);
		let mut tx = b.uow.begin().await.unwrap();
		record(tx.as_mut(), &event).await.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(b.audit_types().await, ["authorization_code_issued"]);
		assert!(b.outbox.pending().await.unwrap().is_empty());
	}

	// NFR-008
	#[tokio::test(flavor = "multi_thread")]
	async fn the_audit_trail_is_immutable() {
		let Some(b) = Backend::postgres("the_audit_trail_is_immutable").await else {
			return;
		};
		let mut tx = b.uow.begin().await.unwrap();
		record(
			tx.as_mut(),
			&rejection(RejectionReason::CodeReuse, Some("app-web")),
		)
		.await
		.unwrap();
		tx.commit().await.unwrap();
		let Probe::Postgres(pg) = &b.probe else {
			unreachable!()
		};
		for sql in [
			"UPDATE audit_events SET ip = '10.0.0.1'",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			assert!(pg.exec(sql).await.is_err(), "{sql}");
		}
		assert_eq!(b.audit_types().await, ["code_reuse"]);
	}

	// NFR-003, NFR-004: only digests are stored
	#[tokio::test(flavor = "multi_thread")]
	async fn no_secret_value_is_stored_in_clear() {
		let Some(b) = Backend::postgres("no_secret_value_is_stored_in_clear").await else {
			return;
		};
		let mut tx = b.uow.begin().await.unwrap();
		tx.pending_requests().insert(&pending(7)).await.unwrap();
		tx.codes()
			.insert(&code(7, "app-web", SUB, "s-1"))
			.await
			.unwrap();
		tx.refresh_families()
			.insert(&family("fam-1", "app-web", SUB, "s-1", 7))
			.await
			.unwrap();
		let assertion = UsedAssertion::new(client("svc"), "clear-jti", at(60)).unwrap();
		tx.used_assertions()
			.record_if_new(&assertion, at(0))
			.await
			.unwrap();
		tx.commit().await.unwrap();
		let Probe::Postgres(pg) = &b.probe else {
			unreachable!()
		};
		let secrets = [
			PendingRequestId::from_entropy([7; 32]).expose().to_owned(),
			BrowserBinding::from_entropy([7; 32]).expose().to_owned(),
			AuthorizationCodeValue::from_entropy([7; 32])
				.expose()
				.to_owned(),
			RefreshTokenValue::from_entropy([7; 32]).expose().to_owned(),
			"clear-jti".to_owned(),
		];
		for table in TABLES {
			for secret in &secrets {
				let sql = format!(
					"SELECT count(*) FROM {table} t WHERE position('{secret}' in t::text) > 0"
				);
				assert_eq!(pg.count(&sql).await, 0, "{table}");
			}
		}
	}

	// A bulk revocation that starts during a rotation sees its new token.
	#[tokio::test(flavor = "multi_thread")]
	async fn a_revocation_waits_for_the_rotation_in_progress() {
		let Some(b) = Backend::postgres("a_revocation_waits_for_the_rotation_in_progress").await
		else {
			return;
		};
		let mut tx = b.uow.begin().await.unwrap();
		tx.refresh_families()
			.insert(&family("fam-1", "app-web", SUB, "s-1", 10))
			.await
			.unwrap();
		tx.commit().await.unwrap();

		let mut rotation = b.uow.begin().await.unwrap();
		let mut found = rotation
			.refresh_families()
			.find_by_token_for_update(&refresh_hash(10))
			.await
			.unwrap()
			.unwrap();
		found
			.rotate(
				&refresh_hash(10),
				&client("app-web"),
				None,
				refresh_hash(11),
				None,
				at(1),
			)
			.unwrap();
		rotation.refresh_families().save(&found).await.unwrap();
		rotation
			.access_tokens()
			.insert(&user_token("t-new", "app-web", SUB, "s-1", 1))
			.await
			.unwrap();

		let uow = Arc::clone(&b.uow);
		let revocation = tokio::spawn(async move {
			let mut tx = uow.begin().await.unwrap();
			let scope = RevocationScope::Client(client("app-web"));
			let families = tx
				.refresh_families()
				.find_active_for_update(&scope, at(2))
				.await
				.unwrap();
			let tokens = tx
				.access_tokens()
				.find_active_for_update(&scope, at(2))
				.await
				.unwrap();
			(families, tokens.len())
		});
		tokio::time::sleep(Duration::from_millis(300)).await;
		assert!(!revocation.is_finished(), "the family must be locked");
		rotation.commit().await.unwrap();
		let (families, tokens) = revocation.await.unwrap();
		assert_eq!(families[0].data().family.token, refresh_hash(11));
		assert_eq!(tokens, 1);
	}
}
