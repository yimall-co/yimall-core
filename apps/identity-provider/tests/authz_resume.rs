//! The whole authorization code flow until the code (US-006, US-007):
//! `/authorize` → the sign-in screens of `authentication` → `/authorize/resume`
//! → redirect to the client, with the real adapters between both contexts, a
//! client that behaves as a browser without JavaScript, and the attacks on the
//! way back; and from the code to the tokens at `/token`, signed by
//! `key-management`. In memory.

#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::app::{
	AuditSecurity, IdentityAccounts as IdentityContext, KeyManagement, KeyManagementAdapters,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::authentication::application::ports::{
	AuthorizationResultSink, PendingRequestId as SignInRequestId,
};
use identity_provider::authentication::domain::{
	CloseCause, SessionId as SessionIdOfAuthentication,
};
use identity_provider::authentication::infrastructure::memory::ManualClock as AuthnClock;
use identity_provider::authentication::infrastructure::{
	AuthenticationAdapters, AuthorizationAcl, IdentityAccountsAcl,
};
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router as authn_router,
};
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::{
	ClientAuthenticator, ClientAuthenticatorPorts, ClientCrypto, CodeExchange, CodeExchangePorts,
	GrantHandlers, GrantType, IdTokenHints, Logout, LogoutPorts, PendingInteractions, RefreshGrant,
	RefreshGrantPorts, RequestObjects, ResumeAuthorization, ResumeAuthorizationPorts,
	RevocationNotices, StartAuthorization, StartAuthorizationPorts, TokenEndpoint,
	TokenEndpointPorts, TokenIssuer,
};
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::acl::{
	AuthenticationSessions, IdentityAccounts, KeyManagementIssuerKeys, KeyManagementSigner,
};
use identity_provider::authorization::infrastructure::memory::{InMemoryStore, ManualClock};
use identity_provider::authorization::infrastructure::{
	CachingClientKeys, OsEntropy, ProvisionalConsent, RustCryptoClientJose, SignInScreens,
};
use identity_provider::authorization::interface::http::{
	AuthorizeHttpState, LogoutHttpState, ResumeHttpState, TokenHttpState, build_logout_router,
	build_resume_router, build_router as authorize_router, build_token_router,
};
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::identity_and_accounts::domain::{AccountState, AdminRole};
use identity_provider::key_management::application::{PublishedJwks, SignPayload};
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

const ISSUER: &str = "https://idp.yimall.co";
const EMAIL: &str = "ana@yimall.co";
const OTHER_EMAIL: &str = "luis@yimall.co";
const CB: &str = "https://app.yimall.co/callback";
const BYE: &str = "https://app.yimall.co/bye";
const API: &str = "https://api.yimall.co";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
/// The one of `CHALLENGE` (RFC 7636, appendix B).
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CLIENT_SECRET: &str = "s3cr3t";

#[derive(Default)]
struct Clients {
	suspended: AtomicBool,
	third_party: AtomicBool,
	down: AtomicBool,
}

#[async_trait]
impl ClientDirectory for Clients {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("down"));
		}
		let state = if self.suspended.load(Ordering::SeqCst) {
			ClientState::Suspended
		} else {
			ClientState::Active
		};
		let trust = if self.third_party.load(Ordering::SeqCst) {
			ClientTrust::ThirdParty
		} else {
			ClientTrust::FirstParty
		};
		Ok((client_id == "app-web").then(|| RegisteredClient {
			client_id: ClientId::parse(client_id).unwrap(),
			state,
			trust,
			open_registration: false,
			tokens_invalid_before: None,
			redirect_uris: vec![CB.to_owned()],
			post_logout_redirect_uris: vec![BYE.to_owned()],
			grant_types: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
			scopes: ScopeSet::parse("openid profile email offline_access").unwrap(),
			auth_method: AuthMethod::SecretBasic,
			assertion_alg: None,
			keys: ClientKeys::None,
			id_token_alg: SigningAlg::Rs256,
			id_token_encryption: None,
			userinfo_alg: None,
			userinfo_encryption: None,
			request_object_alg: None,
		}))
	}

	async fn verify_secret(&self, _: &str, secret: &str) -> Result<bool, DomainError> {
		Ok(secret == CLIENT_SECRET)
	}
}

/// The real directory, unless the test disables the account.
struct Accounts {
	real: IdentityAccounts,
	disabled: AtomicBool,
}

#[async_trait]
impl AccountDirectory for Accounts {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
		let mut account = self.real.find(sub).await?;
		if self.disabled.load(Ordering::SeqCst)
			&& let Some(account) = &mut account
		{
			account.status = AccountStatus::Inactive(
				identity_provider::authorization::domain::AccountState::Deactivated,
			);
		}
		Ok(account)
	}
}

/// The stand-in of `consent-and-grants`, unless the test scripts an answer.
struct Consent {
	provisional: ProvisionalConsent,
	decision: Mutex<Option<ConsentDecision>>,
	result: Mutex<ConsentResult>,
	asked: Mutex<Vec<ConsentQuery>>,
}

#[async_trait]
impl ConsentService for Consent {
	async fn decide(&self, query: &ConsentQuery) -> Result<ConsentDecision, DomainError> {
		self.asked.lock().unwrap().push(query.clone());
		let scripted = self.decision.lock().unwrap().clone();
		match scripted {
			Some(decision) => Ok(decision),
			None => self.provisional.decide(query).await,
		}
	}

	async fn result(
		&self,
		_: &PendingRequestId,
		_: &Subject,
	) -> Result<ConsentResult, DomainError> {
		Ok(self.result.lock().unwrap().clone())
	}

	fn screen_location(&self, id: &PendingRequestId) -> String {
		self.provisional.screen_location(id)
	}
}

/// T-11 revokes; here the notices are only recorded.
#[derive(Default)]
struct Ended(Mutex<Vec<(SessionId, RevocationCause)>>);

#[async_trait]
impl SessionEnded for Ended {
	async fn session_ended(
		&self,
		sid: &SessionId,
		cause: RevocationCause,
	) -> Result<(), DomainError> {
		self.0.lock().unwrap().push((sid.clone(), cause));
		Ok(())
	}
}

struct NoFetch;

#[async_trait]
impl JwksFetcher for NoFetch {
	async fn fetch(&self, _: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		Err(DomainError::unavailable("no network"))
	}
}

struct Unused;

#[async_trait]
impl RequestObjectDecrypter for Unused {
	async fn decrypt(&self, _: &str) -> Result<Vec<u8>, DecryptError> {
		Err(DecryptError::Unavailable)
	}
}

#[async_trait]
impl IssuerKeys for Unused {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		Err(DomainError::unavailable("unused"))
	}
}

struct System {
	router: Router,
	store: InMemoryStore,
	clock: Arc<ManualClock>,
	authn_clock: Arc<AuthnClock>,
	clients: Arc<Clients>,
	accounts: Arc<Accounts>,
	consent: Arc<Consent>,
	interactions: Arc<PendingInteractions>,
	authentication: AuthenticationAdapters,
	signer: Arc<SignPayload>,
	keys: JwkSet,
}

fn now() -> i64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_secs() as i64
}

async fn system() -> System {
	let config = AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "unused.pem".into(),
		tls_key_path: "unused.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: None,
		max_body_bytes: 64 * 1024,
		database_url: None,
		context_databases: Default::default(),
	};
	let audit = AuditSecurity::in_memory(
		&config,
		&AuditConfig::from_lookup(|_| None).expect("configuration"),
		ISSUER,
	);
	let mut identity = IdentityContext::in_memory(&config, &audit, |_| None).expect("identity");
	// Same storage, fast hasher.
	let seeds = Harness::from_adapters(
		identity.adapters.clone(),
		identity.adapters.unit_of_work.clone(),
	);
	identity.adapters = seeds.adapters.clone();
	for email in [EMAIL, OTHER_EMAIL] {
		seeds
			.seed_credentials(email, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
	}
	let source = &identity.adapters;

	// authorization
	let start_at = Timestamp::from_epoch_secs(now());
	let store = InMemoryStore::new();
	let clock = Arc::new(ManualClock::new(start_at));
	let clients = Arc::new(Clients::default());
	let interactions = Arc::new(PendingInteractions::new(
		Arc::new(store.clone()),
		Arc::new(store.clone()),
		clock.clone(),
	));

	// authentication, connected to it
	let authn_clock = Arc::new(AuthnClock::new(start_at));
	let acl = Arc::new(AuthorizationAcl::new(
		interactions.clone(),
		Arc::new(RevocationNotices::new(
			Arc::new(store.clone()),
			clock.clone(),
		)),
	));
	let authentication = AuthenticationAdapters::in_memory()
		.with_clock(authn_clock.clone())
		.with_authorization(acl.clone(), acl)
		.with_identity(IdentityAccountsAcl::new(
			source.verify_credentials(),
			source.list_second_factors(),
			source.account_query.clone(),
		));

	let accounts = Arc::new(Accounts {
		real: IdentityAccounts::new(source.query_account()),
		disabled: AtomicBool::new(false),
	});
	let consent = Arc::new(Consent {
		provisional: ProvisionalConsent::new(clients.clone()),
		decision: Mutex::new(None),
		result: Mutex::new(ConsentResult::NotFound),
		asked: Mutex::new(Vec::new()),
	});
	let jose = Arc::new(RustCryptoClientJose::new(Arc::new(OsEntropy)));
	let crypto = ClientCrypto::new(
		jose.clone(),
		Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
	);
	let catalog = ResourceCatalog::new(
		vec![ResourceServer::new(
			ResourceUri::parse(API).unwrap(),
			ClientId::parse("rs-api").unwrap(),
		)],
		&ResourceUri::parse(API).unwrap(),
	)
	.unwrap();
	let master = STANDARD.encode([7_u8; 32]);
	let config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone())
	});
	let adapters = KeyManagementAdapters::in_memory(&config);
	let queries = adapters.queries.clone();
	let km = KeyManagement::start(adapters).await.unwrap();
	let issuer_keys = Arc::new(KeyManagementIssuerKeys::new(Arc::new(PublishedJwks::new(
		queries,
	))));
	let keys = issuer_keys.published().await.unwrap();
	let logout = Logout::new(LogoutPorts {
		clients: clients.clone(),
		id_token_hints: IdTokenHints::new(jose.clone(), issuer_keys, ISSUER.to_owned()),
		uow: Arc::new(store.clone()),
		interaction: Arc::new(SignInScreens),
		entropy: Arc::new(OsEntropy),
		clock: clock.clone(),
	});
	let start = StartAuthorization::new(StartAuthorizationPorts {
		clients: clients.clone(),
		request_objects: RequestObjects::new(
			crypto,
			jose.clone(),
			Arc::new(Unused),
			clock.clone(),
			ISSUER.to_owned(),
		),
		id_token_hints: IdTokenHints::new(jose, Arc::new(Unused), ISSUER.to_owned()),
		resources: Arc::new(catalog),
		uow: Arc::new(store.clone()),
		interaction: Arc::new(SignInScreens),
		entropy: Arc::new(OsEntropy),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
	});
	let resume = ResumeAuthorization::new(ResumeAuthorizationPorts {
		pending: Arc::new(store.clone()),
		clients: clients.clone(),
		accounts: accounts.clone(),
		sessions: Arc::new(AuthenticationSessions::new(
			authentication.session_queries.clone(),
		)),
		consent: consent.clone(),
		interaction: Arc::new(SignInScreens),
		uow: Arc::new(store.clone()),
		entropy: Arc::new(OsEntropy),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
	});
	let authorize = AuthorizeHttpState::new(Arc::new(start), Arc::new(OsEntropy));
	let router = authorize_router(authorize.clone())
		.merge(build_resume_router(ResumeHttpState {
			resume: Arc::new(resume),
			authorize: authorize.clone(),
		}))
		.merge(build_logout_router(LogoutHttpState {
			logout: Arc::new(logout),
			authorize,
		}))
		.merge(authn_router(AuthnHttpState::new(
			authentication.login_flow(),
			authentication.second_factor_flow(),
			AllowedOrigin::from_issuer(ISSUER).unwrap(),
		)));
	System {
		router,
		store,
		clock,
		authn_clock,
		clients,
		accounts,
		consent,
		interactions,
		authentication,
		signer: km.signer.clone(),
		keys,
	}
}

impl System {
	fn advance(&self, secs: i64) {
		self.clock.advance_secs(secs);
		self.authn_clock.advance_secs(secs);
	}

	/// The stored code of a successful answer.
	async fn code(&self, page: &Page) -> AuthorizationCodeData {
		let value = AuthorizationCodeValue::parse(&page.param("code").expect("a code")).unwrap();
		let mut tx = UnitOfWork::begin(&self.store).await.unwrap();
		tx.codes()
			.find_for_update(&value.hash())
			.await
			.unwrap()
			.expect("stored code")
			.data()
			.clone()
	}

	fn codes_issued(&self) -> usize {
		self.store
			.audit_events()
			.iter()
			.filter(|event| event.event_type() == "authorization_code_issued")
			.count()
	}
}

struct Page {
	status: StatusCode,
	headers: HeaderMap,
	body: String,
}

impl Page {
	fn location(&self) -> &str {
		self.headers
			.get(header::LOCATION)
			.map_or("", |value| value.to_str().unwrap())
	}

	fn param(&self, name: &str) -> Option<String> {
		let query = self.location().split_once('?')?.1;
		form_urlencoded::parse(query.as_bytes())
			.find(|(key, _)| key == name)
			.map(|(_, value)| value.into_owned())
	}

	/// Where the `meta` refresh of the page goes.
	fn refresh(&self) -> &str {
		let tag = "<meta http-equiv=\"refresh\" content=\"0; url=";
		let start = self
			.body
			.find(tag)
			.unwrap_or_else(|| panic!("{}", self.body))
			+ tag.len();
		&self.body[start..start + self.body[start..].find('"').unwrap()]
	}

	fn assert_redirect_to_client(&self) {
		assert_eq!(self.status, StatusCode::SEE_OTHER, "{}", self.body);
		assert!(
			self.location().starts_with(&format!("{CB}?")),
			"{}",
			self.location()
		);
		assert_eq!(self.param("state").as_deref(), Some("xyz"));
		assert_eq!(self.param("iss").as_deref(), Some(ISSUER));
		assert_eq!(self.headers[header::CACHE_CONTROL], "no-store");
	}

	fn assert_error(&self, error: &str) {
		self.assert_redirect_to_client();
		assert_eq!(self.param("error").as_deref(), Some(error));
		assert_eq!(self.param("code"), None);
	}

	fn assert_error_page(&self) {
		assert_eq!(self.status, StatusCode::BAD_REQUEST, "{}", self.location());
		assert_eq!(self.location(), "");
		assert!(self.body.contains("Identificador de correlación"));
	}
}

struct Browser<'a> {
	router: &'a Router,
	cookies: BTreeMap<String, String>,
}

impl<'a> Browser<'a> {
	fn new(router: &'a Router) -> Self {
		Self {
			router,
			cookies: BTreeMap::new(),
		}
	}

	async fn send(&mut self, method: Method, uri: &str, form: Option<String>) -> Page {
		let mut builder = Request::builder().method(method).uri(uri);
		if !self.cookies.is_empty() {
			let line = self
				.cookies
				.iter()
				.map(|(name, value)| format!("{name}={value}"))
				.collect::<Vec<_>>()
				.join("; ");
			builder = builder.header(header::COOKIE, line);
		}
		if form.is_some() {
			builder = builder
				.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
				.header(header::ORIGIN, ISSUER);
		}
		let mut request = builder.body(Body::from(form.unwrap_or_default())).unwrap();
		request.extensions_mut().insert(ConnectInfo(
			"203.0.113.5:44321".parse::<SocketAddr>().unwrap(),
		));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let (parts, body) = response.into_parts();
		for value in parts.headers.get_all(header::SET_COOKIE) {
			let pair = value.to_str().unwrap().split(';').next().unwrap();
			let (name, value) = pair.split_once('=').unwrap();
			if value.is_empty() {
				self.cookies.remove(name);
			} else {
				self.cookies.insert(name.to_owned(), value.to_owned());
			}
		}
		let bytes = body.collect().await.unwrap().to_bytes();
		Page {
			status: parts.status,
			headers: parts.headers,
			body: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn get(&mut self, uri: &str) -> Page {
		self.send(Method::GET, uri, None).await
	}

	/// `/authorize` with `extra` parameters; returns the pending request id.
	async fn authorize(&mut self, extra: &[(&str, &str)]) -> String {
		let mut pairs = vec![
			("response_type", "code"),
			("client_id", "app-web"),
			("redirect_uri", CB),
			("state", "xyz"),
			("nonce", "n-1"),
			("scope", "openid profile"),
			("code_challenge", CHALLENGE),
			("code_challenge_method", "S256"),
		];
		pairs.retain(|(name, _)| extra.iter().all(|(other, _)| other != name));
		pairs.extend_from_slice(extra);
		let query = form_urlencoded::Serializer::new(String::new())
			.extend_pairs(pairs)
			.finish();
		let page = self.get(&format!("/authorize?{query}")).await;
		assert_eq!(page.status, StatusCode::SEE_OTHER, "{}", page.location());
		page.location()
			.strip_prefix("/signin/requests/")
			.unwrap_or_else(|| panic!("{}", page.location()))
			.to_owned()
	}

	/// Opens the sign-in of the request and posts the form ending in `action`.
	async fn post_screen(&mut self, id: &str, action: &str, fields: &[(&str, &str)]) -> Page {
		let page = self.get(&format!("/signin/requests/{id}")).await;
		assert_eq!(page.status, StatusCode::OK, "{}", page.body);
		let csrf = "name=\"csrf_token\" value=\"";
		let start = page.body.find(csrf).unwrap() + csrf.len();
		let token = &page.body[start..start + page.body[start..].find('"').unwrap()];
		let mut form = form_urlencoded::Serializer::new(String::new());
		form.append_pair("csrf_token", token)
			.extend_pairs(fields.iter().copied());
		self.send(
			Method::POST,
			&format!("/signin/requests/{id}/{action}"),
			Some(form.finish()),
		)
		.await
	}

	/// Signs in and returns the page that goes back to `authorization`.
	async fn sign_in(&mut self, id: &str, email: &str) -> Page {
		let page = self
			.post_screen(
				id,
				"login",
				&[("identifier", email), ("password", PASSWORD)],
			)
			.await;
		assert_eq!(page.status, StatusCode::OK, "{}", page.body);
		assert_eq!(page.refresh(), format!("/authorize/resume/{id}"));
		page
	}

	async fn resume(&mut self, id: &str) -> Page {
		self.get(&format!("/authorize/resume/{id}")).await
	}

	/// The whole flow with a sign-in.
	async fn flow(&mut self, extra: &[(&str, &str)]) -> (String, Page) {
		let id = self.authorize(extra).await;
		self.sign_in(&id, EMAIL).await;
		let answer = self.resume(&id).await;
		(id, answer)
	}

	/// A request answered by SSO: `/signin` redirects without a screen.
	async fn silent(&mut self, id: &str) -> Page {
		let page = self.get(&format!("/signin/requests/{id}")).await;
		assert_eq!(page.status, StatusCode::SEE_OTHER, "{}", page.body);
		assert_eq!(page.location(), format!("/authorize/resume/{id}"));
		self.resume(id).await
	}
}

// FR-032, FR-036, FR-043, FR-044, FR-045, US-007
#[tokio::test]
async fn a_sign_in_ends_with_a_single_use_code_at_the_client() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let claims = r#"{"id_token":{"email":null}}"#;
	let (id, answer) = browser.flow(&[("claims", claims)]).await;
	answer.assert_redirect_to_client();
	let code = system.code(&answer).await;
	assert_eq!(code.client_id.as_str(), "app-web");
	assert_eq!(code.redirect_uri.as_str(), CB);
	assert_eq!(code.scopes.to_string(), "openid profile");
	assert_eq!(code.resources.to_strings(), [API]);
	assert_eq!(code.nonce.as_ref().unwrap().as_str(), "n-1");
	assert_eq!(code.claims.id_token[0].name, "email");
	assert_eq!(code.authentication.acr.as_str(), "pwd");
	assert_eq!(code.authentication.amr.values(), ["pwd"]);
	assert_eq!(code.expires_at, code.issued_at.plus_secs(60));
	assert_eq!(system.codes_issued(), 1);
	// FR-138: an issuance is not published.
	assert!(system.store.outbox().pending().await.unwrap().is_empty());
	let asked = system.consent.asked.lock().unwrap().clone();
	assert_eq!(asked[0].request_id.expose(), id);
	assert!(!asked[0].prompt_consent);

	// D-02: the request answers once.
	browser.resume(&id).await.assert_error_page();
	assert_eq!(system.codes_issued(), 1);

	// FR-033: the next one needs no screen, same session.
	let next = browser.authorize(&[]).await;
	let answer = browser.silent(&next).await;
	answer.assert_redirect_to_client();
	let again = system.code(&answer).await;
	assert_eq!(again.authentication.sid, code.authentication.sid);
}

// D-01: the request belongs to the browser that started it
#[tokio::test]
async fn another_browser_cannot_take_the_code() {
	let system = system().await;
	let mut attacker = Browser::new(&system.router);
	let mut victim = Browser::new(&system.router);
	// The attacker starts and makes the victim sign in.
	let id = attacker.authorize(&[]).await;
	victim.sign_in(&id, EMAIL).await;
	// Attacker: the binding cookie but not the session.
	attacker.resume(&id).await.assert_error_page();
	// Attacker with a session of another account.
	let other = attacker.authorize(&[]).await;
	attacker.sign_in(&other, OTHER_EMAIL).await;
	attacker.resume(&id).await.assert_error_page();
	// Victim: the session but not the binding cookie, or another one.
	victim.resume(&id).await.assert_error_page();
	victim.authorize(&[]).await;
	victim.resume(&id).await.assert_error_page();
	assert_eq!(system.codes_issued(), 0);
	// Nor can a browser without cookies, and `HEAD` issues nothing.
	Browser::new(&system.router)
		.resume(&id)
		.await
		.assert_error_page();
	let head = attacker
		.send(Method::HEAD, &format!("/authorize/resume/{other}"), None)
		.await;
	assert_eq!(head.status, StatusCode::METHOD_NOT_ALLOWED);
	assert_eq!(system.codes_issued(), 0);
	attacker.resume(&other).await.assert_redirect_to_client();
}

// FR-040, FR-037, FR-125
#[tokio::test]
async fn outcomes_without_user_go_back_to_the_client_as_errors() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let id = browser.authorize(&[]).await;
	let cancelled = browser.post_screen(&id, "cancel", &[]).await;
	assert_eq!(cancelled.refresh(), format!("/authorize/resume/{id}"));
	// Only the browser that started the request gets the answer.
	Browser::new(&system.router)
		.resume(&id)
		.await
		.assert_error_page();
	browser.resume(&id).await.assert_error("access_denied");
	browser.resume(&id).await.assert_error_page();

	let id = browser.authorize(&[("prompt", "none")]).await;
	browser.silent(&id).await.assert_error("login_required");

	for (outcome, error) in [
		(
			NoUserOutcome::AccountSelectionRequired,
			"account_selection_required",
		),
		(NoUserOutcome::InteractionRequired, "interaction_required"),
	] {
		let id = browser.authorize(&[("prompt", "none")]).await;
		assert!(
			system
				.interactions
				.without_user(&id, outcome)
				.await
				.unwrap()
		);
		browser.resume(&id).await.assert_error(error);
	}
}

// FR-034, FR-037, decision D-02
#[tokio::test]
async fn a_stale_authentication_is_asked_again() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	browser.flow(&[]).await.1.assert_redirect_to_client();
	system.advance(100);

	for silent in [false, true] {
		let mut extra = vec![("max_age", "300")];
		if silent {
			extra.push(("prompt", "none"));
		}
		let id = browser.authorize(&extra).await;
		// `authentication` hands the session over while it is young enough…
		let page = browser.get(&format!("/signin/requests/{id}")).await;
		assert_eq!(page.location(), format!("/authorize/resume/{id}"));
		// …and it is too old when the browser comes back.
		system.advance(300);
		let answer = browser.resume(&id).await;
		if silent {
			answer.assert_error("login_required");
		} else {
			assert_eq!(answer.location(), format!("/signin/requests/{id}"));
			browser.sign_in(&id, EMAIL).await;
			browser.resume(&id).await.assert_redirect_to_client();
		}
		system.advance(10);
	}

	// `prompt=login` with an authentication older than the request.
	let id = browser.authorize(&[]).await;
	let first = browser.silent(&id).await;
	let old = system.code(&first).await.authentication;
	system.advance(5);
	let id = browser.authorize(&[("prompt", "login")]).await;
	assert!(system.interactions.authenticated(&id, old).await.unwrap());
	let answer = browser.resume(&id).await;
	assert_eq!(answer.location(), format!("/signin/requests/{id}"));
}

// FR-039, FR-041, decision D-08
#[tokio::test]
async fn what_was_obtained_has_to_satisfy_the_request() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let (_, answer) = browser.flow(&[]).await;
	let session = system.code(&answer).await.authentication;
	let essential = r#"{"id_token":{"acr":{"essential":true,"values":["mfa"]}}}"#;
	let id = browser.authorize(&[("claims", essential)]).await;
	system
		.interactions
		.authenticated(&id, session)
		.await
		.unwrap();
	browser.resume(&id).await.assert_error("access_denied");
}

// FR-119, BR-026, FR-052
#[tokio::test]
async fn an_expired_request_or_a_closed_session_issues_nothing() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let id = browser.authorize(&[]).await;
	browser.sign_in(&id, EMAIL).await;
	system.advance(600);
	browser.resume(&id).await.assert_error_page();

	let id = browser.authorize(&[]).await;
	let page = browser.get(&format!("/signin/requests/{id}")).await;
	assert_eq!(page.status, StatusCode::SEE_OTHER);
	// The session ends before the browser comes back.
	let held = browser.cookies.clone();
	system.advance(1);
	let sid = system
		.authentication
		.session_queries
		.valid_sessions_of_cookies(
			&session_cookies(&held),
			Timestamp::from_epoch_secs(now() + 601),
		)
		.await
		.unwrap()[0]
		.sid
		.clone();
	let mut tx = system.authentication.unit_of_work.begin().await.unwrap();
	tx.sessions().delete(&sid).await.unwrap();
	tx.commit().await.unwrap();
	browser.resume(&id).await.assert_error_page();
	assert_eq!(system.codes_issued(), 0);
}

fn session_cookies(
	cookies: &BTreeMap<String, String>,
) -> Vec<identity_provider::authentication::domain::SlotCookie> {
	use identity_provider::authentication::domain::{SessionCookie, SessionSlot, SlotCookie};
	SessionSlot::ALL
		.into_iter()
		.filter_map(|slot| {
			let value = cookies.get(&format!("__Host-idp_session_{}", slot.index()))?;
			Some(SlotCookie::new(slot, SessionCookie::parse(value)?.hash()))
		})
		.collect()
}

// FR-040, FR-042, FR-131 to FR-135, FR-038
#[tokio::test]
async fn the_consent_of_the_user_decides_what_is_granted() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	*system.consent.decision.lock().unwrap() = Some(ConsentDecision::Required);

	// FR-131
	let id = browser.authorize(&[("prompt", "consent")]).await;
	browser.sign_in(&id, EMAIL).await;
	let asked = browser.resume(&id).await;
	assert_eq!(asked.status, StatusCode::SEE_OTHER);
	assert_eq!(asked.location(), format!("/consent/requests/{id}"));
	assert!(system.consent.asked.lock().unwrap()[0].prompt_consent);
	let back = format!("/authorize/consent/{id}");
	// FR-133, FR-134
	for result in [ConsentResult::NotFound, ConsentResult::Undecided] {
		*system.consent.result.lock().unwrap() = result;
		browser.get(&back).await.assert_error_page();
	}
	// D-01 also on this way back.
	*system.consent.result.lock().unwrap() = ConsentResult::Accepted(Consented {
		scopes: ScopeSet::parse("openid email").unwrap(),
		claims: RequestedClaims::default(),
	});
	Browser::new(&system.router)
		.get(&back)
		.await
		.assert_error_page();
	// FR-042: only what was trimmed and consented.
	let answer = browser.get(&back).await;
	answer.assert_redirect_to_client();
	assert_eq!(system.code(&answer).await.scopes.to_string(), "openid");
	browser.get(&back).await.assert_error_page();

	// FR-040
	let id = browser.authorize(&[]).await;
	browser.silent(&id).await;
	*system.consent.result.lock().unwrap() = ConsentResult::Rejected;
	browser
		.get(&format!("/authorize/consent/{id}"))
		.await
		.assert_error("access_denied");

	// FR-038
	let id = browser.authorize(&[("prompt", "none")]).await;
	browser.silent(&id).await.assert_error("consent_required");

	// FR-135
	*system.consent.decision.lock().unwrap() = Some(ConsentDecision::ClientNotActive);
	let id = browser.authorize(&[]).await;
	browser.silent(&id).await.assert_error_page();
	assert_eq!(system.codes_issued(), 1);
}

// Decision D-03, FR-005, FR-121, FR-129
#[tokio::test]
async fn what_cannot_be_verified_issues_nothing() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	browser.flow(&[]).await.1.assert_redirect_to_client();

	// `consent-and-grants` cannot answer for a third party.
	system.clients.third_party.store(true, Ordering::SeqCst);
	let id = browser.authorize(&[]).await;
	browser
		.silent(&id)
		.await
		.assert_error("temporarily_unavailable");
	system.clients.third_party.store(false, Ordering::SeqCst);

	// FR-129
	system.accounts.disabled.store(true, Ordering::SeqCst);
	let id = browser.authorize(&[]).await;
	browser.silent(&id).await.assert_error("access_denied");
	system.accounts.disabled.store(false, Ordering::SeqCst);

	// The storage refuses the commit: nothing is issued.
	let id = browser.authorize(&[]).await;
	browser.get(&format!("/signin/requests/{id}")).await;
	system.store.fail_next_commit();
	browser
		.resume(&id)
		.await
		.assert_error("temporarily_unavailable");
	assert_eq!(system.codes_issued(), 1);

	// FR-121, then FR-005.
	let id = browser.authorize(&[]).await;
	browser.get(&format!("/signin/requests/{id}")).await;
	system.clients.down.store(true, Ordering::SeqCst);
	browser
		.resume(&id)
		.await
		.assert_error("temporarily_unavailable");
	system.clients.down.store(false, Ordering::SeqCst);
	system.clients.suspended.store(true, Ordering::SeqCst);
	browser.resume(&id).await.assert_error_page();
	assert_eq!(system.codes_issued(), 1);
}

// FR-052, FR-053, BR-026: the notice of an ended session reaches the revoker
#[tokio::test]
async fn an_ended_session_is_passed_on_with_its_cause() {
	let store = InMemoryStore::new();
	let ended = Arc::new(Ended::default());
	let acl = AuthorizationAcl::new(
		Arc::new(PendingInteractions::new(
			Arc::new(store.clone()),
			Arc::new(store),
			Arc::new(ManualClock::new(Timestamp::from_epoch_secs(now()))),
		)),
		ended.clone(),
	);
	let sid = SessionIdOfAuthentication::generate().unwrap();
	for cause in CloseCause::ALL {
		acl.session_closed(&sid, cause).await.unwrap();
	}
	let expected = sid.as_str();
	let seen = ended.0.lock().unwrap();
	assert!(seen.iter().all(|(sid, _)| sid.as_str() == expected));
	assert_eq!(
		seen.iter().map(|(_, cause)| *cause).collect::<Vec<_>>(),
		[
			RevocationCause::Logout,
			RevocationCause::AccountDeactivation(None),
			RevocationCause::PasswordRecovery,
			RevocationCause::PasswordChange,
			RevocationCause::SessionExpiration,
		]
	);
	assert_eq!(
		acl.return_location(&SignInRequestId::parse("r-1").unwrap()),
		"/authorize/resume/r-1"
	);
}

/// `/token` over the same storage, clients and accounts, with the signer of
/// `key-management`. Returns its router and the published keys.
async fn token_endpoint(system: &System) -> (Router, JwkSet) {
	let store = Arc::new(system.store.clone());
	let clock = system.clock.clone();
	let crypto = || {
		ClientCrypto::new(
			Arc::new(RustCryptoClientJose::new(Arc::new(OsEntropy))),
			Arc::new(CachingClientKeys::new(Arc::new(NoFetch), clock.clone())),
		)
	};
	let issuer = Arc::new(TokenIssuer::new(
		Arc::new(KeyManagementSigner::new(system.signer.clone())),
		crypto(),
		Arc::new(OsEntropy),
		ISSUER.to_owned(),
	));
	let refresh = RefreshGrant::new(RefreshGrantPorts {
		clients: system.clients.clone(),
		accounts: system.accounts.clone(),
		tokens: store.clone(),
		uow: store.clone(),
		clock: clock.clone(),
		entropy: Arc::new(OsEntropy),
		issuer: issuer.clone(),
	});
	let exchange = CodeExchange::new(CodeExchangePorts {
		clients: system.clients.clone(),
		accounts: system.accounts.clone(),
		codes: store.clone(),
		uow: store.clone(),
		clock: clock.clone(),
		entropy: Arc::new(OsEntropy),
		issuer,
	});
	let authenticator = ClientAuthenticator::new(ClientAuthenticatorPorts {
		clients: system.clients.clone(),
		crypto: crypto(),
		uow: store.clone(),
		clock: clock.clone(),
		issuer: ISSUER.to_owned(),
		token_endpoint: format!("{ISSUER}/token"),
	});
	let endpoint = TokenEndpoint::new(TokenEndpointPorts {
		authenticator: Arc::new(authenticator),
		attempts: store.clone(),
		uow: store,
		clock,
		grants: GrantHandlers::new()
			.with(GrantType::AuthorizationCode, Arc::new(exchange))
			.with(GrantType::RefreshToken, Arc::new(refresh)),
	});
	let router = build_token_router(TokenHttpState::new(Arc::new(endpoint)), |route| route);
	(router, system.keys.clone())
}

async fn exchange(router: &Router, code: &str) -> (StatusCode, Value) {
	token_request(
		router,
		&[
			("grant_type", "authorization_code"),
			("code", code),
			("redirect_uri", CB),
			("code_verifier", VERIFIER),
		],
	)
	.await
}

async fn token_request(router: &Router, pairs: &[(&str, &str)]) -> (StatusCode, Value) {
	let body = form_urlencoded::Serializer::new(String::new())
		.extend_pairs(pairs.iter().copied())
		.finish();
	let basic = STANDARD.encode(format!("app-web:{CLIENT_SECRET}"));
	let request = Request::builder()
		.method(Method::POST)
		.uri("/token")
		.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
		.header(header::AUTHORIZATION, format!("Basic {basic}"))
		.body(Body::from(body))
		.unwrap();
	let response = router.clone().oneshot(request).await.unwrap();
	let status = response.status();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	(status, serde_json::from_slice(&bytes).unwrap())
}

// FR-043, FR-059 to FR-061, FR-074 to FR-076, FR-079, FR-080
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_ends_with_tokens_signed_by_the_issuer() {
	let system = system().await;
	let (token_router, keys) = token_endpoint(&system).await;
	let mut browser = Browser::new(&system.router);
	let claims = r#"{"id_token":{"email":null}}"#;
	let (_, answer) = browser.flow(&[("claims", claims)]).await;
	answer.assert_redirect_to_client();
	let code = answer.param("code").expect("a code");
	let sub = system.code(&answer).await.authentication.sub;

	let (status, tokens) = exchange(&token_router, &code).await;
	assert_eq!(status, StatusCode::OK, "{tokens}");
	assert_eq!(tokens["token_type"], "Bearer");
	assert_eq!(tokens["expires_in"], 900);
	assert_eq!(tokens["scope"], "openid profile");
	assert_eq!(tokens.get("refresh_token"), None);
	let jose = RustCryptoClientJose::new(Arc::new(OsEntropy));
	let claims_of = |name: &str| {
		let jwt = tokens[name].as_str().expect(name);
		let jws = jose.verify(jwt, &keys, &[SigningAlg::Rs256]).unwrap();
		serde_json::from_slice::<Value>(&jws.payload).unwrap()
	};
	let access = claims_of("access_token");
	assert_eq!(access["iss"], ISSUER);
	assert_eq!(access["sub"], sub.as_str());
	assert_eq!(access["client_id"], "app-web");
	assert_eq!(access["aud"], serde_json::json!([API, ISSUER]));
	assert_eq!(access["acr"], "pwd");
	let id = claims_of("id_token");
	assert_eq!(id["sub"], sub.as_str());
	assert_eq!(id["aud"], "app-web");
	assert_eq!(id["nonce"], "n-1");
	assert_eq!(id["email"], EMAIL);
	assert_eq!(id["amr"], serde_json::json!(["pwd"]));
	assert_eq!(id["auth_time"], access["auth_time"]);

	let (status, again) = exchange(&token_router, &code).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(again["error"], "invalid_grant");
	let jti = Jti::parse(access["jti"].as_str().unwrap()).unwrap();
	let stored = TokenQueries::access_token(&system.store, &jti)
		.await
		.unwrap()
		.expect("recorded");
	assert_eq!(
		stored.data().revocation.unwrap().cause,
		RevocationCause::CodeReuse
	);
}

// ---- Logout (US-016) ---------------------------------------------------------

/// What a sign-in left: the browser, its tokens and the `/token` endpoint.
struct SignedIn {
	token_router: Router,
	tokens: Value,
}

async fn signed_in(system: &System, browser: &mut Browser<'_>, email: &str) -> SignedIn {
	let (token_router, _) = token_endpoint(system).await;
	let id = browser
		.authorize(&[("scope", "openid offline_access")])
		.await;
	browser.sign_in(&id, email).await;
	let answer = browser.resume(&id).await;
	answer.assert_redirect_to_client();
	let (status, tokens) = exchange(&token_router, &answer.param("code").unwrap()).await;
	assert_eq!(status, StatusCode::OK, "{tokens}");
	SignedIn {
		token_router,
		tokens,
	}
}

impl SignedIn {
	fn id_token(&self) -> &str {
		self.tokens["id_token"].as_str().unwrap()
	}

	/// The stored cause of the access token, if it was revoked.
	async fn cause(&self, system: &System) -> Option<RevocationCause> {
		let jwt = self.tokens["access_token"].as_str().unwrap();
		let jose = RustCryptoClientJose::new(Arc::new(OsEntropy));
		let jws = jose
			.verify(jwt, &system.keys, &[SigningAlg::Rs256])
			.unwrap();
		let claims: Value = serde_json::from_slice(&jws.payload).unwrap();
		let jti = Jti::parse(claims["jti"].as_str().unwrap()).unwrap();
		TokenQueries::access_token(&system.store, &jti)
			.await
			.unwrap()
			.expect("recorded")
			.data()
			.revocation
			.map(|revocation| revocation.cause)
	}

	async fn refresh(&self) -> (StatusCode, Value) {
		let token = self.tokens["refresh_token"].as_str().unwrap();
		token_request(
			&self.token_router,
			&[("grant_type", "refresh_token"), ("refresh_token", token)],
		)
		.await
	}
}

fn logout_uri(pairs: &[(&str, &str)]) -> String {
	let query = form_urlencoded::Serializer::new(String::new())
		.extend_pairs(pairs.iter().copied())
		.finish();
	format!("/logout?{query}")
}

/// The value of a hidden field of a screen.
fn hidden<'a>(body: &'a str, name: &str) -> &'a str {
	let tag = format!("name=\"{name}\" value=\"");
	let start = body.find(&tag).unwrap_or_else(|| panic!("{name}: {body}")) + tag.len();
	&body[start..start + body[start..].find('"').unwrap()]
}

impl Page {
	/// The id of the logout this answer of `/logout` handed to `authentication`.
	fn logout_id(&self) -> String {
		assert_eq!(self.status, StatusCode::SEE_OTHER, "{}", self.body);
		assert_eq!(self.headers[header::CACHE_CONTROL], "no-store");
		assert!(self.headers.contains_key(header::STRICT_TRANSPORT_SECURITY));
		self.location()
			.strip_prefix("/signin/logout?request=")
			.unwrap_or_else(|| panic!("{}", self.location()))
			.to_owned()
	}

	fn assert_signed_out(&self) {
		assert_eq!(self.status, StatusCode::OK, "{}", self.location());
		assert_eq!(self.location(), "");
		assert!(self.body.contains("Sesión cerrada"), "{}", self.body);
	}
}

impl Browser<'_> {
	async fn start_logout(&mut self, pairs: &[(&str, &str)]) -> String {
		self.get(&logout_uri(pairs)).await.logout_id()
	}

	/// Posts the form of the confirmation screen.
	async fn answer_logout(&mut self, id: &str, action: &str) -> Page {
		let page = self.get(&format!("/signin/logout?request={id}")).await;
		assert_eq!(page.status, StatusCode::OK, "{}", page.body);
		let mut form = form_urlencoded::Serializer::new(String::new());
		for name in ["csrf_token", "sid", "request"] {
			form.append_pair(name, hidden(&page.body, name));
		}
		self.send(
			Method::POST,
			&format!("/signin/logout/{action}"),
			Some(form.finish()),
		)
		.await
	}

	async fn finish_logout(&mut self, id: &str) -> Page {
		self.get(&format!("/logout/resume/{id}")).await
	}

	/// Confirms and follows the way back.
	async fn confirm_logout(&mut self, id: &str) -> Page {
		let page = self.answer_logout(id, "confirm").await;
		assert_eq!(page.status, StatusCode::OK, "{}", page.body);
		assert_eq!(page.refresh(), format!("/logout/resume/{id}"));
		self.finish_logout(id).await
	}

	async fn has_session(&mut self) -> bool {
		let id = self.authorize(&[("prompt", "none")]).await;
		let answer = self.silent(&id).await;
		answer.param("code").is_some()
	}
}

// FR-098, FR-101 to FR-103, FR-126, BR-015: login, tokens and logout
#[tokio::test(flavor = "multi_thread")]
async fn a_logout_closes_the_session_revokes_its_tokens_and_returns_to_the_client() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let held = signed_in(&system, &mut browser, EMAIL).await;
	assert_eq!(held.cause(&system).await, None);

	let id = browser
		.start_logout(&[
			("id_token_hint", held.id_token()),
			("client_id", "app-web"),
			("post_logout_redirect_uri", BYE),
			("state", "st 1&x"),
			("logout_hint", EMAIL),
		])
		.await;
	let answer = browser.confirm_logout(&id).await;
	assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
	assert_eq!(answer.location(), format!("{BYE}?state=st+1%26x"));
	assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");

	assert_eq!(held.cause(&system).await, Some(RevocationCause::Logout));
	let (status, refused) = held.refresh().await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(refused["error"], "invalid_grant");
	assert!(!browser.has_session().await);
	// It answers once.
	browser.finish_logout(&id).await.assert_error_page();
}

// FR-099: nothing is closed
#[tokio::test(flavor = "multi_thread")]
async fn a_logout_request_that_cannot_be_trusted_closes_nothing() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let held = signed_in(&system, &mut browser, EMAIL).await;
	let hint = held.id_token();
	// The signature of another token on this payload.
	let access = held.tokens["access_token"].as_str().unwrap();
	let forged = format!(
		"{}.{}",
		hint.rsplit_once('.').unwrap().0,
		access.rsplit_once('.').unwrap().1
	);
	let long = "s".repeat(513);
	for pairs in [
		vec![("id_token_hint", forged.as_str())],
		vec![("id_token_hint", "not-a-token")],
		// An access token is not an ID token.
		vec![("id_token_hint", access)],
		vec![("id_token_hint", hint), ("client_id", "app-otra")],
		vec![("state", "a"), ("state", "b")],
		vec![("client_id", "app-web"), ("state", long.as_str())],
	] {
		let page = browser.get(&logout_uri(&pairs)).await;
		page.assert_error_page();
	}
	assert!(browser.has_session().await);
	assert_eq!(held.cause(&system).await, None);
}

// FR-100, FR-104
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_redirected_ends_in_the_signed_out_page() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let unregistered = [("client_id", "app-web"), ("post_logout_redirect_uri", CB)];
	let unknown_client = [("client_id", "nadie"), ("post_logout_redirect_uri", BYE)];
	let no_client = [("post_logout_redirect_uri", BYE), ("state", "st-1")];
	for pairs in [&unregistered, &unknown_client, &no_client] {
		let held = signed_in(&system, &mut browser, EMAIL).await;
		let id = browser.start_logout(pairs).await;
		browser.confirm_logout(&id).await.assert_signed_out();
		assert_eq!(held.cause(&system).await, Some(RevocationCause::Logout));
	}
	// By POST, without `state`: the URI as registered.
	signed_in(&system, &mut browser, EMAIL).await;
	let form = form_urlencoded::Serializer::new(String::new())
		.extend_pairs([("client_id", "app-web"), ("post_logout_redirect_uri", BYE)])
		.finish();
	let id = browser
		.send(Method::POST, "/logout", Some(form))
		.await
		.logout_id();
	let answer = browser.confirm_logout(&id).await;
	assert_eq!(answer.location(), BYE);
}

// FR-103: with nothing to close the logout has proceeded already
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_without_the_session_goes_straight_back() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let pairs = [
		("client_id", "app-web"),
		("post_logout_redirect_uri", BYE),
		("state", "st-1"),
	];
	let id = browser.start_logout(&pairs).await;
	let page = browser.get(&format!("/signin/logout?request={id}")).await;
	assert_eq!(page.status, StatusCode::SEE_OTHER, "{}", page.body);
	assert_eq!(page.location(), format!("/logout/resume/{id}"));
	let answer = browser.finish_logout(&id).await;
	assert_eq!(answer.location(), format!("{BYE}?state=st-1"));

	// The hint names another user: this session is not the one to close.
	let ana = signed_in(&system, &mut browser, EMAIL).await;
	let mut other = Browser::new(&system.router);
	let luis = signed_in(&system, &mut other, OTHER_EMAIL).await;
	let id = other
		.start_logout(&[("id_token_hint", ana.id_token())])
		.await;
	let page = other.get(&format!("/signin/logout?request={id}")).await;
	assert_eq!(page.location(), format!("/logout/resume/{id}"));
	other.finish_logout(&id).await.assert_signed_out();
	assert!(other.has_session().await);
	assert_eq!(luis.cause(&system).await, None);
	assert_eq!(ana.cause(&system).await, None);
}

// Decisions D-01 and D-07, FR-057 of `authentication`
#[tokio::test(flavor = "multi_thread")]
async fn the_return_needs_the_same_browser_and_a_confirmation() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let held = signed_in(&system, &mut browser, EMAIL).await;
	let pairs = [("client_id", "app-web"), ("post_logout_redirect_uri", BYE)];

	let id = browser.start_logout(&pairs).await;
	browser.finish_logout(&id).await.assert_error_page();
	let rejected = browser.answer_logout(&id, "reject").await;
	assert!(rejected.body.contains("Tu sesión sigue abierta"));
	assert_eq!(rejected.location(), "");
	browser.finish_logout(&id).await.assert_error_page();
	assert!(browser.has_session().await);

	let id = browser.start_logout(&pairs).await;
	browser.answer_logout(&id, "confirm").await;
	Browser::new(&system.router)
		.finish_logout(&id)
		.await
		.assert_error_page();
	let head = browser
		.send(Method::HEAD, &format!("/logout/resume/{id}"), None)
		.await;
	assert_eq!(head.status, StatusCode::METHOD_NOT_ALLOWED);
	let head = browser.send(Method::HEAD, "/logout", None).await;
	assert_eq!(head.status, StatusCode::METHOD_NOT_ALLOWED);
	assert_eq!(browser.finish_logout(&id).await.location(), BYE);
	assert_eq!(held.cause(&system).await, Some(RevocationCause::Logout));

	// It lasts ten minutes, and an unknown one is not a screen.
	let id = browser.start_logout(&pairs).await;
	system.advance(600);
	let page = browser.get(&format!("/signin/logout?request={id}")).await;
	assert_eq!(page.status, StatusCode::NOT_FOUND);
	browser.finish_logout(&id).await.assert_error_page();
}

// BR-027: a registry that does not answer
#[tokio::test(flavor = "multi_thread")]
async fn a_logout_cannot_start_without_the_registry() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	system.clients.down.store(true, Ordering::SeqCst);
	let page = browser.get(&logout_uri(&[("client_id", "app-web")])).await;
	assert_eq!(page.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(page.location(), "");
}

// The JSON API of `authentication`, the same way back
#[tokio::test(flavor = "multi_thread")]
async fn the_json_logout_hands_back_to_authorization() {
	let system = system().await;
	let mut browser = Browser::new(&system.router);
	let held = signed_in(&system, &mut browser, EMAIL).await;
	let id = browser
		.start_logout(&[("client_id", "app-web"), ("post_logout_redirect_uri", BYE)])
		.await;
	let resolved = browser
		.json("/authn/logout/resolve", json!({"request": id}))
		.await;
	assert_eq!(resolved["action"], "confirm_logout", "{resolved}");
	let done = browser
		.json(
			"/authn/logout/confirm",
			json!({"sid": resolved["session"]["sid"], "request": id}),
		)
		.await;
	let location = format!("/logout/resume/{id}");
	assert_eq!(
		done,
		json!({"action": "return_to_authorization", "location": location})
	);
	assert_eq!(browser.finish_logout(&id).await.location(), BYE);
	assert_eq!(held.cause(&system).await, Some(RevocationCause::Logout));

	// With nothing to close it goes back at once.
	let id = browser.start_logout(&[("client_id", "app-web")]).await;
	let resolved = browser
		.json("/authn/logout/resolve", json!({"request": id}))
		.await;
	assert_eq!(resolved["action"], "return_to_authorization", "{resolved}");
}

impl Browser<'_> {
	/// A call of the JSON API of `authentication`, with its CSRF protection.
	async fn json(&mut self, uri: &str, body: Value) -> Value {
		self.get("/authn/csrf").await;
		let csrf = self
			.cookies
			.iter()
			.find(|(name, _)| name.contains("csrf"))
			.expect("a csrf cookie")
			.1
			.clone();
		let line = self
			.cookies
			.iter()
			.map(|(name, value)| format!("{name}={value}"))
			.collect::<Vec<_>>()
			.join("; ");
		let mut request = Request::builder()
			.method(Method::POST)
			.uri(uri)
			.header(header::COOKIE, line)
			.header(header::ORIGIN, ISSUER)
			.header(header::CONTENT_TYPE, "application/json")
			.header("x-csrf-token", csrf)
			.body(Body::from(body.to_string()))
			.unwrap();
		request.extensions_mut().insert(ConnectInfo(
			"203.0.113.5:44321".parse::<SocketAddr>().unwrap(),
		));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		serde_json::from_slice(&bytes).unwrap()
	}
}
