//! Use cases and storage of `consent-and-grants`. Every test runs against the
//! in-memory adapters (always) and against PostgreSQL (only with
//! `TEST_DATABASE_URL`, also read from `.env.local`; each test in its own
//! temporary schema). The other contexts are replaced by fakes.

#[path = "consent_use_cases/http.rs"]
mod http;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use identity_provider::consent_and_grants::application::ports::*;
use identity_provider::consent_and_grants::application::*;
use identity_provider::consent_and_grants::domain::*;
use identity_provider::consent_and_grants::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::consent_and_grants::infrastructure::postgres::{
	PgPool, PoolSettings, PostgresOutboxStore, PostgresQueries, PostgresUnitOfWork,
	connect_pool_in_schema, migrate, migration_count,
};
use identity_provider::outbox::{OutboxRelay, OutboxStore, SubscriberRegistry};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use tokio::sync::Semaphore;

const ANA: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const LUIS: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a11";
const ADMIN: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a99";
const APP: &str = "app-a";
const T0: i64 = 1_800_000_000;

// ---- Storage ------------------------------------------------------------------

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
		let name = format!("idp_consent_test_{:016x}", u64::from_be_bytes(random));
		let settings = PoolSettings {
			max_size: 12,
			connection_timeout: Duration::from_secs(20),
		};
		let pool = connect_pool_in_schema(&url, &name, settings)
			.await
			.expect("pool");
		Some(Self { url, name, pool })
	}

	async fn exec(&self, sql: &str) -> Result<(), sea_orm::DbErr> {
		let connection = self.pool.connection();
		connection.execute_unprepared(sql).await.map(|_| ())
	}

	async fn number(&self, sql: &str) -> i64 {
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

enum Probe {
	Memory(InMemoryStore),
	Postgres(PgSchema),
}

struct Storage {
	uow: Arc<dyn UnitOfWork>,
	grants: Arc<dyn GrantQueries>,
	records: Arc<dyn ConsentRecordQueries>,
	audit: Arc<dyn AuditQueries>,
	housekeeping: Arc<dyn HousekeepingStore>,
	outbox: Arc<dyn OutboxStore>,
	probe: Probe,
}

impl Storage {
	fn memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			uow: Arc::new(store.clone()),
			grants: Arc::new(store.clone()),
			records: Arc::new(store.clone()),
			audit: Arc::new(store.clone()),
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
			grants: Arc::new(queries.clone()),
			records: Arc::new(queries.clone()),
			audit: Arc::new(queries.clone()),
			housekeeping: Arc::new(queries),
			outbox: Arc::new(PostgresOutboxStore::new(schema.pool.clone())),
			probe: Probe::Postgres(schema),
		})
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

// ---- The other contexts ---------------------------------------------------------

fn down<T>() -> Result<T, DomainError> {
	Err(DomainError::unavailable("down"))
}

#[derive(Default)]
struct FakeClients {
	clients: Mutex<HashMap<String, Client>>,
	down: Mutex<bool>,
	/// The lookups allowed before the next ones wait for a permit.
	gate: Mutex<Option<(usize, Arc<Semaphore>)>>,
	/// How many lookups reached the gate.
	waiting: Mutex<usize>,
}

impl FakeClients {
	fn change(&self, id: &str, change: impl Fn(&mut Client)) {
		change(self.clients.lock().unwrap().get_mut(id).unwrap());
	}

	/// Until a lookup is held at the gate.
	async fn held(&self) {
		while *self.waiting.lock().unwrap() == 0 {
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
	}
}

#[async_trait]
impl ClientDirectory for FakeClients {
	async fn find(&self, client_id: &ClientId) -> Result<Option<Client>, DomainError> {
		if *self.down.lock().unwrap() {
			return down();
		}
		let found = self
			.clients
			.lock()
			.unwrap()
			.get(client_id.as_str())
			.cloned();
		let wait = match self.gate.lock().unwrap().as_mut() {
			Some((0, gate)) => Some(gate.clone()),
			Some((free, _)) => {
				*free -= 1;
				None
			}
			None => None,
		};
		if let Some(gate) = wait {
			*self.waiting.lock().unwrap() += 1;
			gate.acquire().await.unwrap().forget();
		}
		Ok(found)
	}
}

#[derive(Default)]
struct FakePending {
	requests: Mutex<HashMap<String, PendingRequest>>,
	down: Mutex<bool>,
	clock: Mutex<Option<Arc<ManualClock>>>,
}

#[async_trait]
impl PendingRequests for FakePending {
	async fn find(&self, id: &RequestId) -> Result<Option<PendingRequest>, DomainError> {
		if *self.down.lock().unwrap() {
			return down();
		}
		let now = self.clock.lock().unwrap().as_ref().unwrap().now();
		let requests = self.requests.lock().unwrap();
		Ok(requests
			.get(id.expose())
			.filter(|request| now.is_before(request.expires_at))
			.cloned())
	}
	fn return_location(&self, id: &RequestId) -> String {
		format!("/back/{}", id.expose())
	}
	fn decide_again_location(&self, id: &RequestId) -> String {
		format!("/again/{}", id.expose())
	}
}

#[derive(Default)]
struct FakeSessions {
	open: Mutex<HashSet<String>>,
	down: Mutex<bool>,
}

#[async_trait]
impl BrowserSessions for FakeSessions {
	async fn has_session_of(
		&self,
		sub: &Subject,
		_: &PresentedCookies,
		_: Timestamp,
	) -> Result<bool, DomainError> {
		if *self.down.lock().unwrap() {
			return down();
		}
		Ok(self.open.lock().unwrap().contains(sub.as_str()))
	}
}

/// The first party client of the account pages.
const PAGES: &str = "paginas";

/// The token of a user is `user:<sub>`, issued to the account pages, or
/// `user:<sub>@<client>`; the one of an administrator, `admin`.
#[derive(Default)]
struct FakeAccess {
	refuse: Mutex<Option<AccessError>>,
}

#[async_trait]
impl AccessControl for FakeAccess {
	async fn user(&self, authorization: Option<&str>) -> Result<(Subject, ClientId), AccessError> {
		if let Some(error) = *self.refuse.lock().unwrap() {
			return Err(error);
		}
		authorization
			.and_then(|value| value.strip_prefix("user:"))
			.map(|sub| sub.split_once('@').unwrap_or((sub, PAGES)))
			.and_then(|(sub, client)| {
				Some((Subject::parse(sub).ok()?, ClientId::parse(client).ok()?))
			})
			.ok_or(AccessError::Unauthenticated)
	}
	async fn administrator(&self, authorization: Option<&str>) -> Result<Subject, AccessError> {
		if let Some(error) = *self.refuse.lock().unwrap() {
			return Err(error);
		}
		match authorization {
			Some("admin") => Ok(sub(ADMIN)),
			Some(_) => Err(AccessError::Forbidden),
			None => Err(AccessError::Unauthenticated),
		}
	}
}

#[derive(Default)]
struct FakeTokens {
	revoked: Mutex<Vec<(GrantKey, RevocationCause)>>,
	down: Mutex<bool>,
}

#[async_trait]
impl TokenRevocation for FakeTokens {
	async fn grant_revoked(
		&self,
		grant: &GrantKey,
		cause: RevocationCause,
	) -> Result<(), DomainError> {
		if *self.down.lock().unwrap() {
			return down();
		}
		self.revoked.lock().unwrap().push((grant.clone(), cause));
		Ok(())
	}
}

// ---- World ----------------------------------------------------------------------

struct World {
	storage: Storage,
	clock: Arc<ManualClock>,
	clients: Arc<FakeClients>,
	pending: Arc<FakePending>,
	sessions: Arc<FakeSessions>,
	access: Arc<FakeAccess>,
	tokens: Arc<FakeTokens>,
	relay: OutboxRelay,
	decide: DecideConsent,
	results: ConsentResults,
	screen: Arc<ConsentScreen>,
	user: UserGrants,
	admin: AdminGrants,
	notices: Arc<LifecycleNotices>,
}

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn sub(raw: &str) -> Subject {
	Subject::parse(raw).unwrap()
}

fn client_id(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

fn key(sub_raw: &str, client: &str) -> GrantKey {
	GrantKey::new(sub(sub_raw), client_id(client))
}

fn scopes(raw: &str) -> BTreeSet<Scope> {
	raw.split_whitespace()
		.map(|s| Scope::parse(s).unwrap())
		.collect()
}

fn permissions(scope: &str, claims: &str) -> Permissions {
	Permissions::new(
		scopes(scope),
		claims
			.split_whitespace()
			.map(|c| ClaimName::parse(c).unwrap())
			.collect(),
	)
}

fn third_party(id: &str) -> Client {
	Client {
		client_id: client_id(id),
		active: true,
		first_party: false,
		scopes: scopes("openid profile email offline_access"),
		name: Some(format!("App {id}")),
		logo_uri: Some("https://app.example/logo.png".into()),
		client_uri: None,
		policy_uri: None,
		tos_uri: None,
	}
}

fn context() -> RequestContext {
	RequestContext {
		ip: Some("203.0.113.5".parse().unwrap()),
		user_agent: UserAgent::new("Firefox"),
	}
}

fn request_id(name: &str) -> String {
	format!("{name:-<43}")
}

fn notice(id: &str) -> NoticeId {
	NoticeId::new(NoticeSource::ClientRegistry, id).unwrap()
}

impl World {
	fn new(storage: Storage) -> Self {
		let clock = Arc::new(ManualClock::new(at(0)));
		let clients = Arc::new(FakeClients::default());
		for id in [APP, "app-b"] {
			let mut known = clients.clients.lock().unwrap();
			known.insert(id.into(), third_party(id));
		}
		let pages = Client {
			first_party: true,
			..third_party(PAGES)
		};
		clients.clients.lock().unwrap().insert(PAGES.into(), pages);
		let pending = Arc::new(FakePending::default());
		*pending.clock.lock().unwrap() = Some(clock.clone());
		let sessions = Arc::new(FakeSessions::default());
		sessions.open.lock().unwrap().insert(ANA.into());
		let access = Arc::new(FakeAccess::default());
		let tokens = Arc::new(FakeTokens::default());
		let relay_clock = clock.clone();
		let relay = OutboxRelay::new(
			storage.outbox.clone(),
			TokenRevocationSubscriber::register(
				tokens.clone(),
				storage.uow.clone(),
				clock.clone(),
				SubscriberRegistry::new(),
			),
			Arc::new(move || relay_clock.now()),
		);
		let screen = ConsentScreen::new(ConsentScreenPorts {
			pending: pending.clone(),
			sessions: sessions.clone(),
			clients: clients.clone(),
			grants: storage.grants.clone(),
			records: storage.records.clone(),
			uow: storage.uow.clone(),
			clock: clock.clone(),
		});
		Self {
			decide: DecideConsent::new(clients.clone(), storage.grants.clone()),
			results: ConsentResults::new(storage.records.clone(), pending.clone(), clock.clone()),
			screen: Arc::new(screen),
			user: UserGrants::new(UserGrantsPorts {
				access: access.clone(),
				clients: clients.clone(),
				grants: storage.grants.clone(),
				uow: storage.uow.clone(),
				clock: clock.clone(),
			}),
			admin: AdminGrants::new(AdminGrantsPorts {
				access: access.clone(),
				clients: clients.clone(),
				grants: storage.grants.clone(),
				audit: storage.audit.clone(),
				uow: storage.uow.clone(),
				clock: clock.clone(),
			}),
			notices: Arc::new(LifecycleNotices::new(
				clients.clone(),
				storage.uow.clone(),
				clock.clone(),
			)),
			storage,
			clock,
			clients,
			pending,
			sessions,
			access,
			tokens,
			relay,
		}
	}

	/// A pending request of a user, alive for ten minutes from now.
	fn request(&self, name: &str, who: &str, client: &str, asked: Permissions, prompt: bool) {
		self.pending.requests.lock().unwrap().insert(
			request_id(name),
			PendingRequest {
				sub: Some(sub(who)),
				client_id: client_id(client),
				requested: asked,
				prompt_consent: prompt,
				expires_at: self.clock.now().plus_secs(600),
			},
		);
	}

	fn call(name: &str) -> ScreenCall {
		ScreenCall {
			id: request_id(name),
			cookies: PresentedCookies::default(),
			context: context(),
		}
	}

	/// What the screen of the user of the request, as it is now, sends back.
	fn shown_to(&self, name: &str) -> String {
		let id = RequestId::parse(&request_id(name)).unwrap();
		let requests = self.pending.requests.lock().unwrap();
		let of = requests.get(id.expose()).and_then(|r| r.sub.as_ref());
		of.map_or_else(String::new, |sub| id.shown_to(sub))
	}

	async fn show(&self, name: &str) -> Result<ScreenOutcome, ScreenRefusal> {
		self.screen.show(&Self::call(name)).await
	}

	async fn shown(&self, name: &str) -> Permissions {
		match self.show(name).await.unwrap() {
			ScreenOutcome::Show(view) => view.to_accept,
			other => panic!("{other:?}"),
		}
	}

	async fn accept(&self, name: &str) -> Result<ScreenOutcome, ScreenRefusal> {
		self.screen
			.decide(
				&Self::call(name),
				&self.shown_to(name),
				UserDecision::Accept,
			)
			.await
	}

	async fn reject(&self, name: &str) -> Result<ScreenOutcome, ScreenRefusal> {
		self.screen
			.decide(
				&Self::call(name),
				&self.shown_to(name),
				UserDecision::Reject,
			)
			.await
	}

	/// What Ana decided.
	async fn result(&self, name: &str) -> ConsentStatus {
		self.result_of(name, ANA).await
	}

	async fn result_of(&self, name: &str, who: &str) -> ConsentStatus {
		let id = RequestId::parse(&request_id(name)).unwrap();
		self.results.handle(&id, &sub(who)).await.unwrap()
	}

	/// The whole way to a grant.
	async fn granted(&self, who: &str, client: &str, asked: Permissions) {
		self.sessions.open.lock().unwrap().insert(who.into());
		let name = format!("{}-{client}", &who[34..]);
		self.request(&name, who, client, asked, true);
		self.accept(&name).await.unwrap();
		// Another request may use the name.
		let id = RequestId::parse(&request_id(&name)).unwrap();
		let expired = self.clock.now().plus_secs(600);
		self.storage
			.housekeeping
			.purge_expired(expired)
			.await
			.unwrap();
		assert_eq!(self.storage.records.find(&id.hash()).await.unwrap(), None);
	}

	async fn grant(&self, who: &str, client: &str) -> Option<Grant> {
		self.storage.grants.find(&key(who, client)).await.unwrap()
	}

	async fn decision(&self, asked: Permissions, prompt: bool) -> Result<Decision, DomainError> {
		self.decide
			.handle(DecisionQuery {
				sub: sub(ANA),
				client_id: client_id(APP),
				requested: asked,
				prompt_consent: prompt,
			})
			.await
	}

	/// The audit trail, oldest first.
	async fn audit(&self) -> Vec<AuditEvent> {
		let found = self
			.storage
			.audit
			.search(&AuditFilter::default(), 1)
			.await
			.unwrap();
		found.items.into_iter().rev().collect()
	}

	async fn audit_kinds(&self) -> Vec<&'static str> {
		let events = self.audit().await;
		events.iter().map(|event| event.kind().as_str()).collect()
	}

	async fn published(&self) -> Vec<String> {
		let pending = self.storage.outbox.pending().await.unwrap();
		pending.into_iter().map(|p| p.message.event_type).collect()
	}

	async fn deliver(&self) {
		while self.relay.poll_once().await.unwrap().progress() {}
	}
}

// ---- S1: decision ---------------------------------------------------------------

// FR-002
async fn a_first_party_client_is_granted_everything_without_a_grant(w: World) {
	w.clients.change(APP, |c| c.first_party = true);
	let asked = permissions("openid offline_access", "email");
	for prompt in [false, true] {
		assert_eq!(
			w.decision(asked.clone(), prompt).await.unwrap(),
			Decision::Granted(asked.clone())
		);
	}
	assert_eq!(w.grant(ANA, APP).await, None);
}

// FR-003, FR-004, FR-005, FR-006
async fn a_third_party_client_needs_a_grant_that_covers_what_it_asks(w: World) {
	let asked = permissions("openid profile", "email");
	assert_eq!(
		w.decision(asked.clone(), false).await.unwrap(),
		Decision::Required
	);
	w.granted(ANA, APP, asked.clone()).await;
	assert_eq!(
		w.decision(asked.clone(), false).await.unwrap(),
		Decision::Granted(asked.clone())
	);
	// Part of it is granted as asked, not as remembered.
	assert_eq!(
		w.decision(permissions("openid", ""), false).await.unwrap(),
		Decision::Granted(permissions("openid", ""))
	);
	for more in [
		permissions("openid email", ""),
		permissions("openid", "birthdate"),
	] {
		assert_eq!(w.decision(more, false).await.unwrap(), Decision::Required);
	}
	assert_eq!(w.decision(asked, true).await.unwrap(), Decision::Required);
	// Without `prompt=consent`, `offline_access` was never asked.
	assert_eq!(
		w.decision(permissions("openid offline_access", ""), false)
			.await
			.unwrap(),
		Decision::Granted(permissions("openid", ""))
	);
	assert_eq!(
		w.decision(permissions("offline_access", ""), false)
			.await
			.unwrap(),
		Decision::Granted(Permissions::default())
	);
}

// FR-007, FR-008, FR-044, FR-046
async fn a_decision_reads_the_client_each_time_and_changes_nothing(w: World) {
	let asked = permissions("openid", "");
	w.granted(ANA, APP, asked.clone()).await;
	let before = (w.grant(ANA, APP).await, w.audit().await);
	w.clients.change(APP, |c| c.active = false);
	assert_eq!(
		w.decision(asked.clone(), false).await.unwrap(),
		Decision::ClientNotActive
	);
	w.clients.clients.lock().unwrap().remove(APP);
	assert_eq!(
		w.decision(asked.clone(), false).await.unwrap(),
		Decision::ClientNotActive
	);
	*w.clients.down.lock().unwrap() = true;
	assert!(w.decision(asked, false).await.is_err());
	assert_eq!((w.grant(ANA, APP).await, w.audit().await), before);
}

// ---- S2: screen -----------------------------------------------------------------

// FR-013, FR-015, FR-016
async fn the_screen_shows_what_is_missing_or_everything_with_prompt_consent(w: World) {
	let asked = permissions("openid profile offline_access", "email");
	w.request("first", ANA, APP, asked.clone(), false);
	assert_eq!(
		w.shown("first").await,
		permissions("openid profile", "email")
	);
	w.granted(ANA, APP, permissions("openid", "email")).await;
	assert_eq!(w.shown("first").await, permissions("profile", ""));
	w.request("again", ANA, APP, asked.clone(), true);
	assert_eq!(w.shown("again").await, asked);
	let ScreenOutcome::Show(view) = w.show("again").await.unwrap() else {
		panic!("a screen");
	};
	assert_eq!(view.client.name.as_deref(), Some("App app-a"));
}

// FR-011, FR-012, FR-022, FR-045: nothing is saved
async fn the_error_page_is_shown_and_nothing_is_saved(w: World) {
	let asked = permissions("openid", "");
	w.request("ok", ANA, APP, asked.clone(), false);
	w.request("other", LUIS, APP, asked.clone(), false);
	w.request("nobody", ANA, APP, asked.clone(), false);
	w.pending
		.requests
		.lock()
		.unwrap()
		.get_mut(&request_id("nobody"))
		.unwrap()
		.sub = None;
	for (name, expected) in [
		("unknown", ScreenRefusal::UnusableRequest),
		("nobody", ScreenRefusal::UnusableRequest),
		("other", ScreenRefusal::NoSessionOfTheUser),
	] {
		assert_eq!(w.show(name).await, Err(expected), "{name}");
		assert_eq!(w.accept(name).await, Err(expected), "{name}");
		assert_eq!(w.reject(name).await, Err(expected), "{name}");
	}
	w.clients.change(APP, |c| c.active = false);
	for refused in [
		w.show("ok").await,
		w.accept("ok").await,
		w.reject("ok").await,
	] {
		assert_eq!(refused, Err(ScreenRefusal::ClientNotActive));
	}
	w.clients.change(APP, |c| c.active = true);
	for broken in [&w.clients.down, &w.pending.down, &w.sessions.down] {
		*broken.lock().unwrap() = true;
		for refused in [
			w.show("ok").await,
			w.accept("ok").await,
			w.reject("ok").await,
		] {
			assert_eq!(refused, Err(ScreenRefusal::Unavailable));
		}
		*broken.lock().unwrap() = false;
	}
	w.clock.advance_secs(600);
	assert_eq!(w.show("ok").await, Err(ScreenRefusal::UnusableRequest));
	assert_eq!(w.accept("ok").await, Err(ScreenRefusal::UnusableRequest));
	assert_eq!(w.grant(ANA, APP).await, None);
	assert!(w.audit().await.is_empty());
}

// FR-022: suspended while the decision is being taken
async fn a_client_that_stops_being_active_during_the_decision_gets_nothing(w: World) {
	w.request("ok", ANA, APP, permissions("openid", ""), false);
	let gate = Arc::new(Semaphore::new(0));
	// The first lookup passes with the client active; the one after the lock
	// waits here.
	*w.clients.gate.lock().unwrap() = Some((0, gate.clone()));
	let (screen, shown_to) = (w.screen.clone(), w.shown_to("ok"));
	let accepting = tokio::spawn(async move {
		screen
			.decide(&World::call("ok"), &shown_to, UserDecision::Accept)
			.await
	});
	w.clients.held().await;
	w.clients.change(APP, |c| c.active = false);
	gate.add_permits(2);
	assert_eq!(
		accepting.await.unwrap(),
		Err(ScreenRefusal::ClientNotActive)
	);
	assert_eq!(w.grant(ANA, APP).await, None);
	assert_eq!(w.result("ok").await, ConsentStatus::Undecided);
}

// Decision C-20: one browser, two users
async fn a_decision_is_only_of_the_user_who_saw_the_screen(w: World) {
	w.sessions.open.lock().unwrap().insert(LUIS.into());
	let asked = permissions("openid", "");
	w.request("one", ANA, APP, asked.clone(), false);
	let ScreenOutcome::Show(of_ana) = w.show("one").await.unwrap() else {
		panic!("the screen");
	};
	assert!(!of_ana.shown_to.contains(ANA));
	let ana = Some(sub(ANA));
	let luis = Some(sub(LUIS));
	let switch = |to: &Option<Subject>| {
		let mut requests = w.pending.requests.lock().unwrap();
		requests.get_mut(&request_id("one")).unwrap().sub = to.clone();
	};
	switch(&luis);
	for shown_to in [of_ana.shown_to.as_str(), ""] {
		for decision in [UserDecision::Accept, UserDecision::Reject] {
			let call = World::call("one");
			let decided = w.screen.decide(&call, shown_to, decision).await;
			assert_eq!(decided, Err(ScreenRefusal::OtherUser));
		}
	}
	assert!(w.audit().await.is_empty());
	assert_eq!(w.grant(LUIS, APP).await, None);
	// Ana decides; Luis gets nothing from it, nor changes it.
	switch(&ana);
	w.accept("one").await.unwrap();
	switch(&luis);
	assert_eq!(w.show("one").await, Err(ScreenRefusal::OtherUser));
	assert_eq!(w.accept("one").await, Err(ScreenRefusal::OtherUser));
	assert_eq!(w.result_of("one", LUIS).await, ConsentStatus::NotFound);
	assert_eq!(w.grant(LUIS, APP).await, None);
	assert_eq!(w.result("one").await, ConsentStatus::Accepted(asked));
}

// Decision C-05
async fn a_request_with_nothing_left_to_accept_is_decided_again(w: World) {
	let asked = permissions("openid", "email");
	w.request("tab", ANA, APP, asked.clone(), false);
	w.granted(ANA, APP, asked).await;
	let again = ScreenOutcome::Return(format!("/again/{}", request_id("tab")));
	assert_eq!(w.show("tab").await.unwrap(), again);
	w.request("own", ANA, "app-b", permissions("openid", ""), true);
	w.clients.change("app-b", |c| c.first_party = true);
	let again = ScreenOutcome::Return(format!("/again/{}", request_id("own")));
	assert_eq!(w.show("own").await.unwrap(), again);
}

// ---- S3, S4: the decision of the user ---------------------------------------------

// FR-018, FR-019, FR-021, FR-048
async fn accepting_keeps_the_union_and_the_result(w: World) {
	w.request("one", ANA, APP, permissions("openid", "email"), false);
	assert_eq!(w.result("one").await, ConsentStatus::Undecided);
	let back = ScreenOutcome::Return(format!("/back/{}", request_id("one")));
	assert_eq!(w.accept("one").await.unwrap(), back);
	w.clock.advance_secs(60);
	let asked = permissions("openid profile offline_access", "");
	w.request("two", ANA, APP, asked.clone(), true);
	w.accept("two").await.unwrap();

	let grant = w.grant(ANA, APP).await.unwrap();
	assert_eq!(
		grant.permissions(),
		&permissions("openid profile offline_access", "email")
	);
	assert_eq!(grant.first_granted_at(), at(0));
	assert_eq!(grant.last_extended_at(), at(60));
	for _ in 0..2 {
		assert_eq!(
			w.result("one").await,
			ConsentStatus::Accepted(permissions("openid", "email"))
		);
		assert_eq!(
			w.result("two").await,
			ConsentStatus::Accepted(asked.clone())
		);
	}
	let audit = w.audit().await;
	assert_eq!(audit.len(), 2);
	assert_eq!(audit[0].kind(), AuditKind::GrantCreated);
	assert_eq!(audit[1].kind(), AuditKind::GrantExtended);
	assert_eq!(
		audit[1].permissions(),
		&permissions("profile offline_access", "")
	);
	assert_eq!(audit[1].actor(), &Actor::User(sub(ANA)));
	assert_eq!(audit[1].data().context, context());
	assert!(w.published().await.is_empty());
}

// FR-006: `offline_access` without `prompt=consent` is neither asked nor kept
async fn offline_access_is_not_granted_without_prompt_consent(w: World) {
	let asked = permissions("openid offline_access", "");
	w.request("one", ANA, APP, asked, false);
	w.accept("one").await.unwrap();
	assert_eq!(
		w.result("one").await,
		ConsentStatus::Accepted(permissions("openid", ""))
	);
	assert_eq!(
		w.grant(ANA, APP).await.unwrap().permissions(),
		&permissions("openid", "")
	);
}

// FR-020, FR-048
async fn rejecting_keeps_the_previous_grant(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	let before = w.grant(ANA, APP).await;
	w.clock.advance_secs(5);
	w.request(
		"no",
		ANA,
		APP,
		permissions("openid profile", "email"),
		false,
	);
	let back = ScreenOutcome::Return(format!("/back/{}", request_id("no")));
	assert_eq!(w.reject("no").await.unwrap(), back);
	assert_eq!(w.result("no").await, ConsentStatus::Rejected);
	assert_eq!(w.grant(ANA, APP).await, before);
	let last = w.audit().await.pop().unwrap();
	assert_eq!(last.kind(), AuditKind::ConsentRejected);
	assert_eq!(last.permissions(), &permissions("openid profile", "email"));
}

// FR-023, BR-015
async fn the_first_decision_is_final(w: World) {
	w.request("yes", ANA, APP, permissions("openid", ""), false);
	w.accept("yes").await.unwrap();
	let back = ScreenOutcome::Return(format!("/back/{}", request_id("yes")));
	let (grant, audit) = (w.grant(ANA, APP).await, w.audit().await);
	assert_eq!(w.reject("yes").await.unwrap(), back);
	assert_eq!(w.accept("yes").await.unwrap(), back);
	assert_eq!(w.show("yes").await.unwrap(), back);
	assert_eq!(
		w.result("yes").await,
		ConsentStatus::Accepted(permissions("openid", ""))
	);
	assert_eq!((w.grant(ANA, APP).await, w.audit().await), (grant, audit));

	w.request("no", ANA, "app-b", permissions("openid", ""), false);
	w.reject("no").await.unwrap();
	w.accept("no").await.unwrap();
	assert_eq!(w.result("no").await, ConsentStatus::Rejected);
	assert_eq!(w.grant(ANA, "app-b").await, None);
}

// FR-053, and the purge of section 12
async fn a_result_disappears_with_its_request(w: World) {
	assert_eq!(w.result("never").await, ConsentStatus::NotFound);
	w.request("one", ANA, APP, permissions("openid", ""), false);
	w.accept("one").await.unwrap();
	w.clock.advance_secs(599);
	assert!(matches!(w.result("one").await, ConsentStatus::Accepted(_)));
	assert_eq!(
		w.storage
			.housekeeping
			.purge_expired(w.clock.now())
			.await
			.unwrap(),
		0
	);
	w.clock.advance_secs(1);
	assert_eq!(w.result("one").await, ConsentStatus::NotFound);
	assert_eq!(
		w.storage
			.housekeeping
			.purge_expired(w.clock.now())
			.await
			.unwrap(),
		1
	);
	// FR-025: the grant stays.
	w.clock.advance_secs(10 * 365 * 86_400);
	assert!(w.grant(ANA, APP).await.is_some());
}

// FR-024: decision C-09
async fn a_first_party_client_keeps_no_grant_when_it_is_accepted(w: World) {
	let asked = permissions("openid offline_access", "");
	w.request("one", ANA, APP, asked.clone(), false);
	w.clients.change(APP, |c| c.first_party = true);
	w.accept("one").await.unwrap();
	assert_eq!(w.result("one").await, ConsentStatus::Accepted(asked));
	assert_eq!(w.grant(ANA, APP).await, None);
	assert!(w.audit().await.is_empty());
}

// SPEC section 13, concurrency
async fn two_acceptances_at_once_keep_the_union(w: World) {
	let w = Arc::new(w);
	for round in 0..5 {
		let client = format!("app-{round}");
		w.clients
			.clients
			.lock()
			.unwrap()
			.insert(client.clone(), third_party(&client));
		let mut tasks = Vec::new();
		for (index, scope) in ["openid", "profile", "email", "offline_access"]
			.into_iter()
			.enumerate()
		{
			let name = format!("r{round}-{index}");
			w.request(&name, ANA, &client, permissions(scope, ""), true);
			let w = w.clone();
			tasks.push(tokio::spawn(async move { w.accept(&name).await }));
		}
		for task in tasks {
			task.await.unwrap().unwrap();
		}
		assert_eq!(
			w.grant(ANA, &client).await.unwrap().permissions(),
			&permissions("openid profile email offline_access", "")
		);
	}
	let kinds = w.audit_kinds().await;
	assert_eq!(kinds.iter().filter(|k| **k == "grant_created").count(), 5);
	assert_eq!(kinds.iter().filter(|k| **k == "grant_extended").count(), 15);
}

// FR-023 under concurrency: one request, two tabs, one decision
async fn two_decisions_at_once_leave_one_result(w: World) {
	let w = Arc::new(w);
	for round in 0..5 {
		let client = format!("app-{round}");
		w.clients
			.clients
			.lock()
			.unwrap()
			.insert(client.clone(), third_party(&client));
		let name = format!("r{round}");
		w.request(&name, ANA, &client, permissions("openid", ""), false);
		let (yes, no) = tokio::join!(w.accept(&name), w.reject(&name));
		assert_eq!(yes.unwrap(), no.unwrap());
		let granted = w.grant(ANA, &client).await.is_some();
		match w.result(&name).await {
			ConsentStatus::Accepted(_) => assert!(granted),
			ConsentStatus::Rejected => assert!(!granted),
			other => panic!("{other:?}"),
		}
	}
	assert_eq!(w.audit().await.len(), 5);
}

// SPEC section 13: revoked while the screen is open
async fn accepting_after_a_revocation_creates_a_grant_with_everything(w: World) {
	w.granted(ANA, APP, permissions("openid", "email")).await;
	w.request(
		"open",
		ANA,
		APP,
		permissions("openid profile", "email"),
		false,
	);
	assert_eq!(w.shown("open").await, permissions("profile", ""));
	w.user
		.revoke(Some(&format!("user:{ANA}")), APP, &context())
		.await
		.unwrap();
	w.clock.advance_secs(9);
	w.accept("open").await.unwrap();
	let grant = w.grant(ANA, APP).await.unwrap();
	assert_eq!(grant.permissions(), &permissions("openid profile", "email"));
	assert_eq!(grant.first_granted_at(), at(9));
}

async fn a_failed_commit_saves_nothing(w: World) {
	w.request("one", ANA, APP, permissions("openid", ""), false);
	w.storage.break_next_commit().await;
	assert_eq!(w.accept("one").await, Err(ScreenRefusal::Unavailable));
	assert_eq!(w.grant(ANA, APP).await, None);
	assert_eq!(w.result("one").await, ConsentStatus::Undecided);
	assert!(w.audit().await.is_empty());
}

// ---- S6, S8: the user ---------------------------------------------------------------

// FR-026, FR-030
async fn a_user_lists_only_their_grants_the_last_extended_first(w: World) {
	w.granted(ANA, APP, permissions("openid", "email")).await;
	w.clock.advance_secs(10);
	w.granted(ANA, "app-b", permissions("openid", "")).await;
	w.granted(LUIS, APP, permissions("openid profile", ""))
		.await;
	let ana = format!("user:{ANA}");
	let found = w.user.list(Some(&ana), None).await.unwrap();
	let ids: Vec<&str> = found
		.grants
		.iter()
		.map(|view| view.grant.key().client_id.as_str())
		.collect();
	assert_eq!(ids, ["app-b", APP]);
	assert_eq!(found.grants[1].client_name.as_deref(), Some("App app-a"));
	assert!(found.grants[1].logo_uri.is_some());
	assert!(!found.has_more);
	w.clock.advance_secs(10);
	w.granted(ANA, APP, permissions("openid profile", "")).await;
	let found = w.user.list(Some(&ana), Some("1")).await.unwrap();
	assert_eq!(found.grants[0].grant.key().client_id.as_str(), APP);
	for bad in ["0", "-1", "x", "", "+1"] {
		assert_eq!(
			w.user.list(Some(&ana), Some(bad)).await,
			Err(ApiError::InvalidRequest("page"))
		);
	}
}

// FR-026, FR-031: pages of 100
async fn listings_come_in_pages_of_one_hundred(w: World) {
	for index in 0..101 {
		let client = format!("app-{index:03}");
		let mut tx = w.storage.uow.begin().await.unwrap();
		let mut grant = Grant::open(
			key(ANA, &client),
			permissions("openid", ""),
			at(i64::from(index)),
		)
		.unwrap();
		tx.grants().insert(&grant).await.unwrap();
		for event in grant.pull_events() {
			let event = AuditEvent::of_grant(event, Actor::ClientRegistry, &context());
			record(tx.as_mut(), &event).await.unwrap();
		}
		tx.commit().await.unwrap();
	}
	let ana = format!("user:{ANA}");
	let first = w.user.list(Some(&ana), None).await.unwrap();
	assert_eq!((first.grants.len(), first.has_more), (100, true));
	assert_eq!(first.grants[0].grant.key().client_id.as_str(), "app-100");
	let second = w.user.list(Some(&ana), Some("2")).await.unwrap();
	assert_eq!((second.grants.len(), second.has_more), (1, false));
	assert_eq!(second.grants[0].grant.key().client_id.as_str(), "app-000");
	let filter = RawAuditFilter {
		page: Some("2".into()),
		..RawAuditFilter::default()
	};
	let audit = w
		.admin
		.audit_events(Some("admin"), &filter, &context())
		.await
		.unwrap();
	assert_eq!((audit.events.len(), audit.has_more), (1, false));
}

// FR-028, FR-029, FR-030, FR-035, FR-037
async fn a_user_revokes_only_their_grant(w: World) {
	let asked = permissions("openid", "email");
	w.granted(ANA, APP, asked.clone()).await;
	w.granted(LUIS, APP, asked.clone()).await;
	let ana = format!("user:{ANA}");
	for unknown in ["app-b", "no existe", ""] {
		assert_eq!(
			w.user.revoke(Some(&ana), unknown, &context()).await,
			Err(ApiError::NotFound)
		);
	}
	w.user.revoke(Some(&ana), APP, &context()).await.unwrap();
	assert_eq!(
		w.user.revoke(Some(&ana), APP, &context()).await,
		Err(ApiError::NotFound)
	);
	assert_eq!(w.grant(ANA, APP).await, None);
	assert!(w.grant(LUIS, APP).await.is_some());
	assert_eq!(
		w.decision(asked.clone(), false).await.unwrap(),
		Decision::Required
	);
	let last = w.audit().await.pop().unwrap();
	assert_eq!(last.kind(), AuditKind::GrantRevoked);
	assert_eq!(last.cause(), Some(Cause::User));
	assert_eq!(last.permissions(), &asked);
	w.deliver().await;
	assert_eq!(
		*w.tokens.revoked.lock().unwrap(),
		[(key(ANA, APP), RevocationCause::User)]
	);
	assert!(w.published().await.is_empty());
}

// FR-057, BR-012: only an application of Yimall operates the grants of a user
async fn a_third_party_token_does_not_operate_the_grants(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	for client in [APP, "unknown"] {
		let token = format!("user:{ANA}@{client}");
		let listed = w.user.list(Some(&token), None).await;
		assert!(matches!(listed, Err(ApiError::NotFirstParty)), "{client}");
		let retired = w.user.revoke(Some(&token), APP, &context()).await;
		assert!(matches!(retired, Err(ApiError::NotFirstParty)), "{client}");
	}
	// Trust that is withdrawn stops working.
	w.clients.change(PAGES, |c| c.first_party = false);
	let own = format!("user:{ANA}");
	let listed = w.user.list(Some(&own), None).await;
	assert!(matches!(listed, Err(ApiError::NotFirstParty)));
	w.clients.change(PAGES, |c| c.first_party = true);
	let listed = w.user.list(Some(&own), None).await.unwrap();
	assert_eq!(listed.grants.len(), 1);
}

// FR-027, FR-034, FR-047: refused before anything else
async fn nothing_is_done_for_a_caller_that_is_not_allowed(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	let audit = w.audit().await;
	let page = RawGrantFilter::default();
	for (refusal, expected) in [
		(AccessError::Unauthenticated, ApiError::Unauthenticated),
		(AccessError::MfaRequired, ApiError::MfaRequired),
		(AccessError::Forbidden, ApiError::Forbidden),
		(AccessError::Unavailable, ApiError::Unavailable),
	] {
		*w.access.refuse.lock().unwrap() = Some(refusal);
		let ana = format!("user:{ANA}");
		assert_eq!(w.user.list(Some(&ana), Some("x")).await, Err(expected));
		assert_eq!(
			w.user.revoke(Some(&ana), APP, &context()).await,
			Err(expected)
		);
		assert_eq!(
			w.admin.list(Some("admin"), &page, &context()).await,
			Err(expected)
		);
		assert_eq!(
			w.admin.revoke(Some("admin"), (ANA, APP), &context()).await,
			Err(expected)
		);
		assert_eq!(
			w.admin
				.audit_events(Some("admin"), &RawAuditFilter::default(), &context())
				.await,
			Err(expected)
		);
	}
	assert!(w.grant(ANA, APP).await.is_some());
	assert_eq!(w.audit().await, audit);
}

// FR-036
async fn a_revocation_is_retried_until_authorization_confirms_it(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	*w.tokens.down.lock().unwrap() = true;
	w.user
		.revoke(Some(&format!("user:{ANA}")), APP, &context())
		.await
		.unwrap();
	// 1, 2, 4 … 256, 300, 300 seconds.
	for wait in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300] {
		w.deliver().await;
		assert_eq!(w.published().await, ["grant_revoked"]);
		w.clock.advance_secs(wait);
	}
	*w.tokens.down.lock().unwrap() = false;
	w.deliver().await;
	assert_eq!(w.tokens.revoked.lock().unwrap().len(), 1);
	assert!(w.published().await.is_empty());
}

// ---- S7, S10: the administrator -------------------------------------------------------

// FR-031, FR-032, FR-048
async fn an_administrator_filters_the_grants(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.granted(ANA, "app-b", permissions("openid", "")).await;
	w.granted(LUIS, APP, permissions("openid", "")).await;
	let filter = |sub: Option<&str>, client: Option<&str>| RawGrantFilter {
		sub: sub.map(str::to_owned),
		client_id: client.map(str::to_owned),
		page: None,
	};
	for (filter, expected) in [
		(filter(Some(ANA), None), 2),
		(filter(None, Some(APP)), 2),
		(filter(Some(LUIS), Some(APP)), 1),
		(filter(Some(LUIS), Some("app-b")), 0),
	] {
		let found = w
			.admin
			.list(Some("admin"), &filter, &context())
			.await
			.unwrap();
		assert_eq!(found.grants.len(), expected);
	}
	let last = w.audit().await.pop().unwrap();
	assert_eq!(last.kind(), AuditKind::AdminGrantsQueried);
	assert_eq!(last.actor(), &Actor::Administrator(sub(ADMIN)));
	assert_eq!(last.data().sub, Some(sub(LUIS)));
	assert_eq!(last.data().client_id, Some(client_id("app-b")));
	let count = w.audit().await.len();
	for (bad, parameter) in [
		(filter(None, None), "sub or client_id"),
		(filter(Some("ana"), None), "sub"),
		(filter(None, Some("")), "client_id"),
	] {
		assert_eq!(
			w.admin.list(Some("admin"), &bad, &context()).await,
			Err(ApiError::InvalidRequest(parameter))
		);
	}
	assert_eq!(w.audit().await.len(), count);
}

// FR-033, FR-035
async fn an_administrator_revokes_a_grant(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	for unknown in [(LUIS, APP), (ANA, "app-b"), ("ana", APP)] {
		assert_eq!(
			w.admin.revoke(Some("admin"), unknown, &context()).await,
			Err(ApiError::NotFound)
		);
	}
	w.admin
		.revoke(Some("admin"), (ANA, APP), &context())
		.await
		.unwrap();
	assert_eq!(w.grant(ANA, APP).await, None);
	let last = w.audit().await.pop().unwrap();
	assert_eq!(last.cause(), Some(Cause::Administrator));
	assert_eq!(last.actor(), &Actor::Administrator(sub(ADMIN)));
	w.deliver().await;
	assert_eq!(
		*w.tokens.revoked.lock().unwrap(),
		[(key(ANA, APP), RevocationCause::Administrator)]
	);
}

// FR-050, FR-048
async fn an_administrator_reads_the_audit_trail(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.clock.advance_secs(86_400);
	w.granted(LUIS, APP, permissions("openid", "")).await;
	w.user
		.revoke(Some(&format!("user:{ANA}")), APP, &context())
		.await
		.unwrap();
	let day = |offset: i64| instant::format_rfc3339(at(offset))[..10].to_owned();
	let filter = |kind: Option<&str>, who: Option<&str>, from: Option<String>, to| RawAuditFilter {
		kind: kind.map(str::to_owned),
		sub: who.map(str::to_owned),
		from,
		to,
		page: None,
	};
	for (filter, expected) in [
		(filter(None, None, None, None), 3),
		(filter(Some("grant_created"), None, None, None), 2),
		(filter(None, Some(ANA), None, None), 2),
		(filter(Some("grant_revoked"), Some(LUIS), None, None), 0),
		(filter(None, Some(ANA), Some(day(86_400)), None), 1),
		(filter(None, Some(ANA), None, Some(day(0))), 1),
	] {
		// The audit of the previous queries is left out.
		let found = w
			.admin
			.audit_events(Some("admin"), &filter, &context())
			.await
			.unwrap();
		let events = found
			.events
			.iter()
			.filter(|event| event.kind() != AuditKind::AdminAuditQueried)
			.count();
		assert_eq!(events, expected, "{filter:?}");
	}
	assert_eq!(w.audit_kinds().await.last(), Some(&"admin_audit_queried"));
	for (bad, parameter) in [
		(filter(Some("other"), None, None, None), "type"),
		(filter(None, Some("x"), None, None), "sub"),
		(filter(None, None, Some("ayer".into()), None), "from"),
		(filter(None, None, None, Some("2026-13-01".into())), "to"),
	] {
		assert_eq!(
			w.admin.audit_events(Some("admin"), &bad, &context()).await,
			Err(ApiError::InvalidRequest(parameter))
		);
	}
}

// A query that cannot be audited hands over nothing
async fn a_query_that_cannot_be_audited_is_not_answered(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.storage.break_next_commit().await;
	let filter = RawGrantFilter {
		sub: Some(ANA.into()),
		..RawGrantFilter::default()
	};
	assert_eq!(
		w.admin.list(Some("admin"), &filter, &context()).await,
		Err(ApiError::Unavailable)
	);
}

// ---- S8: the delivery of a revocation ---------------------------------------------

// FR-036, ADR-004: a repeat could revoke the tokens of a later consent
async fn a_revocation_delivered_twice_is_told_once(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	let header = format!("user:{ANA}");
	w.user.revoke(Some(&header), APP, &context()).await.unwrap();
	let mut message = w.storage.outbox.pending().await.unwrap();
	message.retain(|entry| entry.message.event_type == "grant_revoked");
	let message = message.pop().unwrap().message;
	let tokens = w.tokens.clone();
	let registry = TokenRevocationSubscriber::register(
		tokens.clone(),
		w.storage.uow.clone(),
		w.clock.clone(),
		SubscriberRegistry::new(),
	);
	let [subscriber] = registry.for_type("grant_revoked") else {
		panic!("one subscriber");
	};
	// Not confirmed: it is told again.
	*tokens.down.lock().unwrap() = true;
	assert!(subscriber.handle(&message).await.is_err());
	*tokens.down.lock().unwrap() = false;
	for _ in 0..2 {
		subscriber.handle(&message).await.unwrap();
	}
	assert_eq!(tokens.revoked.lock().unwrap().len(), 1);
}

// ---- S9: notices --------------------------------------------------------------------

// FR-040, FR-041, FR-043
async fn a_revoked_client_loses_every_grant_once(w: World) {
	for who in [ANA, LUIS] {
		w.granted(who, APP, permissions("openid", "")).await;
	}
	w.granted(ANA, "app-b", permissions("openid", "")).await;
	w.clients.change(APP, |c| c.active = false);
	assert!(w.grant(ANA, APP).await.is_some(), "FR-041");
	let first = notice("n-1");
	w.notices
		.client_revoked(&first, &client_id(APP))
		.await
		.unwrap();
	assert_eq!(w.grant(ANA, APP).await, None);
	assert_eq!(w.grant(LUIS, APP).await, None);
	assert!(w.grant(ANA, "app-b").await.is_some());
	w.deliver().await;
	let revoked = w.tokens.revoked.lock().unwrap().clone();
	assert_eq!(revoked.len(), 2);
	assert!(
		revoked
			.iter()
			.all(|(_, cause)| *cause == RevocationCause::ClientRevoked)
	);
	assert_eq!(
		w.audit().await.pop().unwrap().actor(),
		&Actor::ClientRegistry
	);
	// Repeated: a grant given meanwhile is not touched.
	w.clients.change(APP, |c| c.active = true);
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.notices
		.client_revoked(&first, &client_id(APP))
		.await
		.unwrap();
	assert!(w.grant(ANA, APP).await.is_some());
}

// Decision C-10: more grants than a batch
async fn a_notice_reaches_every_grant_of_a_client(w: World) {
	let total = NOTICE_BATCH + 5;
	let mut tx = w.storage.uow.begin().await.unwrap();
	for index in 0..total {
		let who = format!("7d4f0c1e-3b52-4a0e-9a53-{index:012x}");
		let scope = if index % 2 == 0 {
			"openid profile"
		} else {
			"profile"
		};
		let grant = Grant::open(key(&who, APP), permissions(scope, "email"), at(0)).unwrap();
		tx.grants().insert(&grant).await.unwrap();
	}
	tx.commit().await.unwrap();
	let left = async || {
		let filter = GrantFilter {
			sub: None,
			client_id: Some(client_id(APP)),
		};
		let mut found = Vec::new();
		for page in 1..=3 {
			found.extend(w.storage.grants.list(&filter, page).await.unwrap().items);
		}
		found
	};
	assert_eq!(left().await.len(), total);
	w.clients.change(APP, |c| c.scopes = scopes("openid"));
	w.notices
		.trust_level_changed(&notice("n-1"), &client_id(APP), TrustLevel::ThirdParty)
		.await
		.unwrap();
	let trimmed = left().await;
	assert_eq!(trimmed.len(), total.div_ceil(2));
	assert!(
		trimmed
			.iter()
			.all(|grant| grant.permissions() == &permissions("openid", "email"))
	);
	w.notices
		.client_revoked(&notice("n-2"), &client_id(APP))
		.await
		.unwrap();
	assert!(left().await.is_empty());
}

// FR-042, FR-051, FR-052
async fn a_trust_change_trims_to_the_registered_scopes(w: World) {
	w.granted(ANA, APP, permissions("openid profile email", "birthdate"))
		.await;
	w.granted(LUIS, APP, permissions("profile", "email")).await;
	w.clients.change(APP, |c| c.scopes = scopes("openid email"));
	let before = w.audit().await.len();
	w.notices
		.trust_level_changed(&notice("up"), &client_id(APP), TrustLevel::FirstParty)
		.await
		.unwrap();
	assert_eq!(w.audit().await.len(), before, "FR-051");
	assert_eq!(
		w.grant(ANA, APP).await.unwrap().permissions(),
		&permissions("openid profile email", "birthdate")
	);
	// An answer is needed to know the scopes: not confirmed.
	*w.clients.down.lock().unwrap() = true;
	let down = notice("down");
	let level = TrustLevel::ThirdParty;
	assert!(
		w.notices
			.trust_level_changed(&down, &client_id(APP), level)
			.await
			.is_err()
	);
	*w.clients.down.lock().unwrap() = false;
	w.notices
		.trust_level_changed(&down, &client_id(APP), level)
		.await
		.unwrap();
	assert_eq!(
		w.grant(ANA, APP).await.unwrap().permissions(),
		&permissions("openid email", "birthdate")
	);
	assert_eq!(w.grant(LUIS, APP).await, None, "FR-052");
	let events = w.audit().await;
	assert_eq!(events.len(), before + 2);
	assert!(
		events[before..]
			.iter()
			.all(|event| event.kind() == AuditKind::GrantTrimmed
				&& event.permissions() == &permissions("profile", "")
				&& event.cause() == Some(Cause::TrustLevelChange))
	);
	// Repeated: not applied again (FR-043).
	w.clients.change(APP, |c| c.scopes = scopes("openid"));
	w.notices
		.trust_level_changed(&down, &client_id(APP), level)
		.await
		.unwrap();
	assert_eq!(w.audit().await.len(), before + 2);
}

// FR-038, FR-039, FR-043
async fn a_deleted_account_loses_every_grant(w: World) {
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.granted(ANA, "app-b", permissions("openid", "")).await;
	w.granted(LUIS, APP, permissions("openid", "")).await;
	let notice = |id: &str| NoticeId::new(NoticeSource::IdentityAndAccounts, id).unwrap();
	for (id, state) in [
		("a", AccountState::Deactivated),
		("b", AccountState::PendingDeletion),
	] {
		w.notices
			.account_state_changed(&notice(id), &sub(ANA), state)
			.await
			.unwrap();
		assert!(w.grant(ANA, APP).await.is_some());
	}
	let before = w.audit().await.len();
	for _ in 0..2 {
		w.notices
			.account_state_changed(&notice("c"), &sub(ANA), AccountState::Deleted)
			.await
			.unwrap();
	}
	assert_eq!(w.grant(ANA, APP).await, None);
	assert_eq!(w.grant(ANA, "app-b").await, None);
	assert!(w.grant(LUIS, APP).await.is_some());
	let events = w.audit().await;
	assert_eq!(events.len(), before + 2);
	assert_eq!(events[before].kind(), AuditKind::GrantDeleted);
	assert_eq!(events[before].actor(), &Actor::IdentityAndAccounts);
	// `authorization` already revokes the tokens of a deleted account.
	assert_eq!(w.published().await, ["grant_deleted", "grant_deleted"]);
	w.deliver().await;
	assert!(w.tokens.revoked.lock().unwrap().is_empty());
}

// The first grant of a pair has no row to lock: the notice waits for it
async fn a_notice_waits_for_the_decision_in_flight(w: World) {
	w.request("ok", ANA, APP, permissions("openid", ""), false);
	let gate = Arc::new(Semaphore::new(0));
	*w.clients.gate.lock().unwrap() = Some((1, gate.clone()));
	let (screen, shown_to) = (w.screen.clone(), w.shown_to("ok"));
	let accepting = tokio::spawn(async move {
		screen
			.decide(&World::call("ok"), &shown_to, UserDecision::Accept)
			.await
	});
	w.clients.held().await;
	let notices = w.notices.clone();
	let revoking = tokio::spawn(async move {
		notices
			.client_revoked(&notice("n-1"), &client_id(APP))
			.await
	});
	tokio::time::sleep(Duration::from_millis(200)).await;
	assert!(!revoking.is_finished());
	gate.add_permits(1);
	accepting.await.unwrap().unwrap();
	revoking.await.unwrap().unwrap();
	assert_eq!(w.grant(ANA, APP).await, None);
	assert_eq!(w.audit_kinds().await, ["grant_created", "grant_revoked"]);
}

// ---- S11 ------------------------------------------------------------------------------

// FR-055
async fn the_membership_is_the_clients_with_a_current_grant(w: World) {
	let membership = GrantMembership::new(w.storage.grants.clone());
	assert!(membership.clients_of(&sub(ANA)).await.unwrap().is_empty());
	w.granted(ANA, "app-b", permissions("openid", "")).await;
	w.granted(ANA, APP, permissions("openid", "")).await;
	w.granted(LUIS, APP, permissions("openid", "")).await;
	assert_eq!(
		membership.clients_of(&sub(ANA)).await.unwrap(),
		[client_id(APP), client_id("app-b")]
	);
	w.user
		.revoke(Some(&format!("user:{ANA}")), APP, &context())
		.await
		.unwrap();
	assert_eq!(
		membership.clients_of(&sub(ANA)).await.unwrap(),
		[client_id("app-b")]
	);
}

// FR-054: the payload `audit-and-security` reads
async fn a_published_event_says_what_was_revoked(w: World) {
	w.granted(ANA, APP, permissions("openid", "email")).await;
	w.user
		.revoke(Some(&format!("user:{ANA}")), APP, &context())
		.await
		.unwrap();
	let pending = w.storage.outbox.pending().await.unwrap();
	assert_eq!(pending.len(), 1);
	assert_eq!(
		pending[0].message.payload,
		serde_json::json!({
			"sub": ANA,
			"client_id": APP,
			"scopes": ["openid"],
			"claims": ["email"],
			"cause": "user",
			"ip": "203.0.113.5",
		})
	);
}

macro_rules! on_every_storage {
	($($name:ident),* $(,)?) => {
		mod memory {
			$(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
			async fn $name() {
				super::$name(super::World::new(super::Storage::memory())).await;
			})*
		}
		mod postgres {
			$(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
			async fn $name() {
				if let Some(storage) = super::Storage::postgres(stringify!($name)).await {
					super::$name(super::World::new(storage)).await;
				}
			})*
		}
	};
}

on_every_storage! {
	a_first_party_client_is_granted_everything_without_a_grant,
	a_third_party_client_needs_a_grant_that_covers_what_it_asks,
	a_third_party_token_does_not_operate_the_grants,
	a_decision_reads_the_client_each_time_and_changes_nothing,
	the_screen_shows_what_is_missing_or_everything_with_prompt_consent,
	the_error_page_is_shown_and_nothing_is_saved,
	a_client_that_stops_being_active_during_the_decision_gets_nothing,
	a_request_with_nothing_left_to_accept_is_decided_again,
	accepting_keeps_the_union_and_the_result,
	offline_access_is_not_granted_without_prompt_consent,
	rejecting_keeps_the_previous_grant,
	the_first_decision_is_final,
	a_result_disappears_with_its_request,
	a_first_party_client_keeps_no_grant_when_it_is_accepted,
	two_acceptances_at_once_keep_the_union,
	two_decisions_at_once_leave_one_result,
	accepting_after_a_revocation_creates_a_grant_with_everything,
	a_failed_commit_saves_nothing,
	a_user_lists_only_their_grants_the_last_extended_first,
	listings_come_in_pages_of_one_hundred,
	a_user_revokes_only_their_grant,
	nothing_is_done_for_a_caller_that_is_not_allowed,
	a_revocation_is_retried_until_authorization_confirms_it,
	an_administrator_filters_the_grants,
	an_administrator_revokes_a_grant,
	an_administrator_reads_the_audit_trail,
	a_query_that_cannot_be_audited_is_not_answered,
	a_decision_is_only_of_the_user_who_saw_the_screen,
	a_revocation_delivered_twice_is_told_once,
	a_revoked_client_loses_every_grant_once,
	a_notice_reaches_every_grant_of_a_client,
	a_trust_change_trims_to_the_registered_scopes,
	a_deleted_account_loses_every_grant,
	a_notice_waits_for_the_decision_in_flight,
	the_membership_is_the_clients_with_a_current_grant,
	a_published_event_says_what_was_revoked,
}

mod postgres_only {
	use super::*;

	// ADR-002
	#[tokio::test]
	async fn everything_lives_in_the_schema_of_the_context() {
		let Some(schema) = PgSchema::create("schema").await else {
			return;
		};
		migrate(&schema.pool).await.unwrap();
		migrate(&schema.pool).await.unwrap();
		let tables = schema
			.number(&format!(
				"SELECT count(*) FROM information_schema.tables WHERE table_schema = '{}'",
				schema.name
			))
			.await;
		// Seven of the context and `seaql_migrations`.
		assert_eq!(tables, 8);
		let applied = schema.number("SELECT count(*) FROM seaql_migrations").await;
		assert_eq!(usize::try_from(applied).unwrap(), migration_count());
		assert!(
			connect_pool_in_schema(&schema.url, "public", PoolSettings::default())
				.await
				.is_err()
		);
	}

	// NFR-009
	#[tokio::test]
	async fn the_audit_trail_cannot_be_changed() {
		let Some(storage) = Storage::postgres("audit").await else {
			return;
		};
		let w = World::new(storage);
		w.granted(ANA, APP, permissions("openid", "")).await;
		let Probe::Postgres(pg) = &w.storage.probe else {
			panic!("PostgreSQL");
		};
		for sql in [
			"UPDATE audit_events SET sub = NULL",
			"DELETE FROM audit_events",
			"TRUNCATE audit_events",
		] {
			assert!(pg.exec(sql).await.is_err(), "{sql}");
		}
	}

	// FR-024, NFR-010
	#[tokio::test]
	async fn the_tables_keep_the_rules_and_no_request_identifier() {
		let Some(storage) = Storage::postgres("rules").await else {
			return;
		};
		let w = World::new(storage);
		w.request("one", ANA, APP, permissions("openid", ""), false);
		w.accept("one").await.unwrap();
		let Probe::Postgres(pg) = &w.storage.probe else {
			panic!("PostgreSQL");
		};
		let now = "now(), now()";
		for values in [
			format!("('{ANA}', '{APP}', '[\"openid\"]', '[]', {now})"),
			format!("('{LUIS}', '{APP}', '[]', '[]', {now})"),
			format!("('{LUIS}', '{APP}', '[\"openid\"]', '[]', now(), now() - interval '1 day')"),
		] {
			let sql = format!("INSERT INTO grants VALUES {values}");
			assert!(pg.exec(&sql).await.is_err(), "{sql}");
		}
		let leaked = pg
			.number(&format!(
				"SELECT count(*) FROM consent_results WHERE request_hash = '{0}' \
				 OR consent_results::text LIKE '%{0}%'",
				request_id("one")
			))
			.await;
		assert_eq!(leaked, 0);
	}
}
