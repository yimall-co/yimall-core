//! `authorization` in the composition root (T-13, US-018, US-025): the composed
//! app serves the whole flow (registration, sign-in, code, tokens, userinfo,
//! refresh, introspection, revocation, logout) with the real adapters between
//! the contexts, publishes its discovery fields and feeds
//! `audit-and-security` (central copy, detections, signals, introspection of
//! the streams API and client membership).
//!
//! It runs in memory and, with `TEST_DATABASE_URL` (also read from
//! `.env.local`), against PostgreSQL in a database of its own, so every context
//! applies its real migrations in its real schema.

#[path = "authz_app/account_pages.rs"]
mod account_pages;
#[path = "authz_app/consent.rs"]
mod consent;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::app::{
	Adapters, AuditSecurity, Authentication, Authorization, IdentityAccounts, KeyManagement,
	KeyManagementAdapters, build_app_with, build_app_with_authorization,
};
use identity_provider::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, ClientId as StreamClientId, ClientIp, DetectionType, IpBlock,
	IpBlockId, StreamStatus, Subject,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::authentication::application::ports::EmailContent;
use identity_provider::authentication::infrastructure::DevEmailSender;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::identity_and_accounts::domain::{
	Account, AccountId, AccountState, AdminRole, RestoredAccount,
};
use identity_provider::identity_and_accounts::infrastructure::DevEmailSender as AccountMailbox;
use identity_provider::identity_and_accounts::infrastructure::memory::ManualClock;
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use identity_provider::outbox::OutboxRelay;
use identity_provider::shared_kernel::Timestamp;
use sea_orm::{
	ConnectionTrait, Database, DatabaseConnection, DatabaseTransaction, TransactionTrait,
};
use serde_json::{Value, json};
use tokio::sync::OnceCell;
use tower::ServiceExt;
use url::{Url, form_urlencoded};

const ISSUER: &str = "https://idp.yimall.co";
/// `IDP_ADMIN_TOKEN`: it only counts while `authorization` is disabled.
const ADMIN: &str = "token-de-administracion-0123456789";
const ADMIN_EMAIL: &str = "jefa@yimall.co";
const EMAIL: &str = "ana@yimall.co";
const OTHER_EMAIL: &str = "luis@yimall.co";
const CB: &str = "https://app.yimall.co/callback";
const BYE: &str = "https://app.yimall.co/bye";
const API: &str = "https://api.yimall.co";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
/// The one of `CHALLENGE` (RFC 7636, appendix B).
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const IP: &str = "203.0.113.5";
/// Well above the timeout of a dependency, below any patience of a client.
const STALL_LIMIT: Duration = Duration::from_secs(8);
const SIGNAL: &str = "https://schemas.openid.net/secevent/caep/event-type/session-revoked";

const DISABLED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-disabled";
const PURGED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-purged";
const ENABLED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-enabled";

struct Registered {
	id: String,
	secret: String,
}

impl Registered {
	fn basic(&self) -> String {
		format!(
			"Basic {}",
			STANDARD.encode(format!("{}:{}", self.id, self.secret))
		)
	}
}

struct App {
	registry_relay: Arc<OutboxRelay>,
	router: Router,
	audit: AuditSecurity,
	identity: IdentityAccounts,
	authentication: Authentication,
	authorization: Option<Authorization>,
	key_management: KeyManagement,
	/// The first party client that signs users in.
	web: Registered,
	/// The resource server of the catalog.
	api: Registered,
	/// The first party client of the administrators.
	console: Registered,
	/// The client of «Mi cuenta».
	pages: Registered,
	/// What `identity-and-accounts` sends.
	account_mail: AccountMailbox,
	/// What `authentication` sends.
	mail: DevEmailSender,
	/// The access token of an administrator with `mfa`.
	administrator: OnceCell<String>,
	/// The clock of `identity-and-accounts`.
	identity_clock: Arc<ManualClock>,
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	text: String,
}

impl Reply {
	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("{}", self.text))
	}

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
			.text
			.find(tag)
			.unwrap_or_else(|| panic!("{}", self.text))
			+ tag.len();
		&self.text[start..start + self.text[start..].find('"').unwrap()]
	}

	fn hidden(&self, name: &str) -> &str {
		let tag = format!("name=\"{name}\" value=\"");
		let start = self
			.text
			.find(&tag)
			.unwrap_or_else(|| panic!("{name}: {}", self.text))
			+ tag.len();
		&self.text[start..start + self.text[start..].find('"').unwrap()]
	}
}

fn encode(pairs: &[(&str, &str)]) -> String {
	form_urlencoded::Serializer::new(String::new())
		.extend_pairs(pairs.iter().copied())
		.finish()
}

async fn send(
	router: &Router,
	method: Method,
	uri: &str,
	headers: &[(&str, &str)],
	body: String,
) -> Reply {
	let mut builder = Request::builder().method(method).uri(uri);
	for (name, value) in headers {
		builder = builder.header(*name, *value);
	}
	let mut request = builder.body(Body::from(body)).unwrap();
	request.extensions_mut().insert(ConnectInfo(
		format!("{IP}:44321").parse::<SocketAddr>().unwrap(),
	));
	let response = router.clone().oneshot(request).await.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = body.collect().await.unwrap().to_bytes();
	Reply {
		status: parts.status,
		headers: parts.headers,
		text: String::from_utf8_lossy(&bytes).into_owned(),
	}
}

const FORM: &str = "application/x-www-form-urlencoded";

async fn post_form(router: &Router, uri: &str, auth: &str, pairs: &[(&str, &str)]) -> Reply {
	let headers = [("content-type", FORM), ("authorization", auth)];
	send(router, Method::POST, uri, &headers, encode(pairs)).await
}

async fn register(
	router: &Router,
	administrator: &str,
	metadata: Value,
	first_party: bool,
) -> Registered {
	let admin = format!("Bearer {administrator}");
	let issued = send(
		router,
		Method::POST,
		"/admin/initial-access-tokens",
		&[("authorization", &admin)],
		String::new(),
	)
	.await;
	assert_eq!(issued.status, StatusCode::CREATED, "{}", issued.text);
	let token = format!(
		"Bearer {}",
		issued.json()["initial_access_token"].as_str().unwrap()
	);
	let registered = send(
		router,
		Method::POST,
		"/register",
		&[
			("authorization", &token),
			("content-type", "application/json"),
		],
		metadata.to_string(),
	)
	.await;
	assert_eq!(
		registered.status,
		StatusCode::CREATED,
		"{}",
		registered.text
	);
	let body = registered.json();
	let client = Registered {
		id: body["client_id"].as_str().unwrap().to_owned(),
		secret: body["client_secret"]
			.as_str()
			.unwrap_or_default()
			.to_owned(),
	};
	if first_party {
		let promoted = send(
			router,
			Method::POST,
			&format!("/admin/clients/{}/promote", client.id),
			&[("authorization", &admin)],
			String::new(),
		)
		.await;
		assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
	}
	client
}

fn copy(adapters: &Adapters) -> Adapters {
	Adapters {
		unit_of_work: adapters.unit_of_work.clone(),
		queries: adapters.queries.clone(),
		hasher: adapters.hasher.clone(),
		generator: adapters.generator.clone(),
		clock: adapters.clock.clone(),
		jwks_fetcher: adapters.jwks_fetcher.clone(),
		publisher: adapters.publisher.clone(),
		admin_authenticator: adapters.admin_authenticator.clone(),
		algorithm_catalog: adapters.algorithm_catalog.clone(),
		outbox: adapters.outbox.clone(),
		subscribers: adapters.subscribers.clone(),
		storage_probe: adapters.storage_probe.clone(),
	}
}

/// Composes the app as `serve` does, over the storage of `database_url`.
async fn compose(database_url: Option<String>, enabled: bool) -> App {
	let config = AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "unused.pem".into(),
		tls_key_path: "unused.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: Some(ADMIN.to_owned()),
		max_body_bytes: 64 * 1024,
		database_url,
		context_databases: Default::default(),
	};
	let mut adapters = Adapters::from_config(&config)
		.await
		.expect("client-registry");
	let registry = build_app_with(&config, copy(&adapters));
	let web = register(
		&registry,
		ADMIN,
		json!({
			"application_type": "web",
			"redirect_uris": [CB],
			"post_logout_redirect_uris": [BYE],
			"grant_types": ["authorization_code", "refresh_token", "client_credentials"],
			"token_endpoint_auth_method": "client_secret_basic",
			"scope": "openid profile email offline_access ssf.manage",
		}),
		true,
	)
	.await;
	let api = register(
		&registry,
		ADMIN,
		json!({
			"application_type": "web",
			"redirect_uris": ["https://api.yimall.co/callback"],
			"token_endpoint_auth_method": "client_secret_basic",
		}),
		true,
	)
	.await;
	let console = register(
		&registry,
		ADMIN,
		json!({
			"application_type": "web",
			"redirect_uris": [CB],
			"token_endpoint_auth_method": "client_secret_basic",
			"scope": "openid",
		}),
		true,
	)
	.await;
	let pages = register(
		&registry,
		ADMIN,
		json!({
			"application_type": "web",
			"client_name": "Mi cuenta",
			"redirect_uris": [format!("{ISSUER}/account/callback")],
			"token_endpoint_auth_method": "none",
			"scope": "openid",
		}),
		true,
	)
	.await;
	let variables: HashMap<&str, String> = if enabled {
		HashMap::from([
			("IDP_AUTHZ_RESOURCE_SERVERS", format!("{}={API}", api.id)),
			("IDP_AUTHZ_DEFAULT_RESOURCE_SERVER", API.to_owned()),
			("IDP_ACCOUNT_PAGES_CLIENT_ID", pages.id.clone()),
		])
	} else {
		HashMap::new()
	};
	let audit_config = AuditConfig::from_lookup(|_| None).expect("configuration");
	let mut audit = AuditSecurity::from_config(&config, &audit_config, ISSUER)
		.await
		.expect("audit");
	let authorization = Authorization::from_config(&config, &adapters, &mut audit, |name| {
		variables.get(name).cloned()
	})
	.await
	.expect("authorization");
	adapters.subscribers = audit.register_client_registry_subscribers(adapters.subscribers);
	if let Some(authorization) = &authorization {
		adapters.subscribers = authorization
			.consent()
			.register_client_registry_subscribers(adapters.subscribers);
	}
	let master = STANDARD.encode([7_u8; 32]);
	let key_config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone())
	});
	let mut key_adapters = KeyManagementAdapters::from_config(&config, &key_config)
		.await
		.expect("key storage");
	key_adapters.subscribers = audit.register_subscribers(key_adapters.subscribers);
	let mut key_management = KeyManagement::start(key_adapters).await.expect("keys");
	audit.connect_key_management(&key_management);
	let mut identity = IdentityAccounts::from_config(&config, &audit, |_| None)
		.await
		.expect("identity");
	// Same storage, fast hasher.
	let seeds = Harness::from_adapters(
		identity.adapters.clone(),
		identity.adapters.unit_of_work.clone(),
	);
	identity.adapters = seeds.adapters.clone();
	seeds
		.seed_credentials(EMAIL, PASSWORD, AccountState::Active, AdminRole::NotGranted)
		.await;
	seeds
		.seed_credentials(
			OTHER_EMAIL,
			PASSWORD,
			AccountState::Active,
			AdminRole::NotGranted,
		)
		.await;
	let administrator = seeds
		.seed_credentials(
			ADMIN_EMAIL,
			PASSWORD,
			AccountState::Active,
			AdminRole::Granted,
		)
		.await;
	seeds
		.adapters
		.store_email_factor()
		.execute(administrator.id())
		.await
		.expect("factor");
	let mut authentication =
		Authentication::from_config(&config, &audit, &identity, ISSUER, |_| None)
			.await
			.expect("authentication");
	let mail = DevEmailSender::new();
	authentication.adapters.email_sender = Arc::new(mail.clone());
	if let Some(authorization) = &authorization {
		authorization.connect_authentication(&mut authentication);
		authorization.connect_audit(&mut audit, &key_management, &identity, ISSUER);
		authorization.connect_administration(
			&mut adapters,
			&mut key_management,
			&mut audit,
			&mut identity,
			&mut authentication,
			ISSUER,
		);
	}
	identity.connect_account_notices(&authentication, authorization.as_ref());
	let registry_relay = adapters.outbox_relay();
	let router = build_app_with_authorization(
		&config,
		adapters,
		&key_management,
		ISSUER,
		&audit,
		&identity,
		&authentication,
		authorization.as_ref(),
	);
	App {
		router,
		audit,
		identity,
		authentication,
		authorization,
		key_management,
		registry_relay,
		web,
		api,
		console,
		pages,
		account_mail: seeds.mail.clone(),
		mail,
		administrator: OnceCell::new(),
		identity_clock: seeds.clock.clone(),
	}
}

/// A browser without JavaScript.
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

	async fn send(&mut self, method: Method, uri: &str, form: Option<String>) -> Reply {
		let cookies = self
			.cookies
			.iter()
			.map(|(name, value)| format!("{name}={value}"))
			.collect::<Vec<_>>()
			.join("; ");
		let mut headers: Vec<(&str, &str)> = Vec::new();
		if !cookies.is_empty() {
			headers.push(("cookie", &cookies));
		}
		if form.is_some() {
			headers.extend([("content-type", FORM), ("origin", ISSUER)]);
		}
		let reply = send(self.router, method, uri, &headers, form.unwrap_or_default()).await;
		for value in reply.headers.get_all(header::SET_COOKIE) {
			let pair = value.to_str().unwrap().split(';').next().unwrap();
			let (name, value) = pair.split_once('=').unwrap();
			if value.is_empty() {
				self.cookies.remove(name);
			} else {
				self.cookies.insert(name.to_owned(), value.to_owned());
			}
		}
		reply
	}

	async fn get(&mut self, uri: &str) -> Reply {
		self.send(Method::GET, uri, None).await
	}

	/// `/authorize`: the identifier of the pending request.
	async fn authorize(&mut self, client_id: &str, asked: &[(&str, &str)]) -> String {
		let mut pairs = vec![
			("response_type", "code"),
			("client_id", client_id),
			("redirect_uri", CB),
			("state", "xyz"),
			("nonce", "n-1"),
			("code_challenge", CHALLENGE),
			("code_challenge_method", "S256"),
		];
		pairs.extend_from_slice(asked);
		let started = self.get(&format!("/authorize?{}", encode(&pairs))).await;
		assert_eq!(started.status, StatusCode::SEE_OTHER, "{}", started.text);
		started
			.location()
			.strip_prefix("/signin/requests/")
			.unwrap_or_else(|| panic!("{}", started.location()))
			.to_owned()
	}

	/// `/authorize` and the sign-in screen: where the browser goes back to.
	async fn until_return(&mut self, client_id: &str) -> String {
		let asked = [
			("scope", "openid profile email offline_access"),
			("prompt", "consent"),
		];
		let id = self.authorize(client_id, &asked).await;
		let screen = self.get(&format!("/signin/requests/{id}")).await;
		assert_eq!(screen.status, StatusCode::OK, "{}", screen.text);
		let form = encode(&[
			("csrf_token", screen.hidden("csrf_token")),
			("identifier", EMAIL),
			("password", PASSWORD),
		]);
		let signed = self
			.send(
				Method::POST,
				&format!("/signin/requests/{id}/login"),
				Some(form),
			)
			.await;
		assert_eq!(signed.status, StatusCode::OK, "{}", signed.text);
		let back = signed.refresh().to_owned();
		assert_eq!(back, format!("/authorize/resume/{id}"));
		back
	}

	/// The whole way to the code.
	async fn sign_in(&mut self, client_id: &str) -> String {
		let back = self.until_return(client_id).await;
		let answer = self.get(&back).await;
		assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text);
		assert_eq!(answer.param("iss").as_deref(), Some(ISSUER));
		assert_eq!(answer.param("state").as_deref(), Some("xyz"));
		answer
			.param("code")
			.unwrap_or_else(|| panic!("{}", answer.location()))
	}

	/// The whole way to the code of an administrator, with the second factor
	/// by email.
	async fn sign_in_administrator(&mut self, app: &App) -> String {
		let asked = [("scope", "openid"), ("acr_values", "mfa")];
		let id = self.authorize(&app.console.id, &asked).await;
		let uri = format!("/signin/requests/{id}");
		let screen = self.get(&uri).await;
		let form = encode(&[
			("csrf_token", screen.hidden("csrf_token")),
			("identifier", ADMIN_EMAIL),
			("password", PASSWORD),
		]);
		let factor = self
			.send(Method::POST, &format!("{uri}/login"), Some(form))
			.await;
		let form = encode(&[("csrf_token", factor.hidden("csrf_token"))]);
		let sent = self
			.send(
				Method::POST,
				&format!("{uri}/second-factor/email-code"),
				Some(form),
			)
			.await;
		assert_eq!(sent.status, StatusCode::OK, "{}", sent.text);
		let code = app
			.mail
			.sent()
			.into_iter()
			.rev()
			.find_map(|message| match message.content {
				EmailContent::OneTimeCode { code, .. } => Some(code.expose().to_owned()),
				EmailContent::SecurityNotice(_) => None,
			})
			.expect("a code by email");
		let form = encode(&[
			("csrf_token", sent.hidden("csrf_token")),
			("factor", "email"),
			("code", &code),
		]);
		let signed = self
			.send(Method::POST, &format!("{uri}/second-factor"), Some(form))
			.await;
		assert_eq!(signed.status, StatusCode::OK, "{}", signed.text);
		let answer = self.get(signed.refresh()).await;
		answer
			.param("code")
			.unwrap_or_else(|| panic!("{}", answer.text))
	}

	/// RP-initiated logout, confirmed on the screen of `authentication`.
	async fn log_out(&mut self, client_id: &str, id_token: &str) -> Reply {
		let query = encode(&[
			("id_token_hint", id_token),
			("client_id", client_id),
			("post_logout_redirect_uri", BYE),
			("state", "bye-1"),
		]);
		let started = self.get(&format!("/logout?{query}")).await;
		assert_eq!(started.status, StatusCode::SEE_OTHER, "{}", started.text);
		let screen_uri = started.location().to_owned();
		let id = screen_uri
			.strip_prefix("/signin/logout?request=")
			.unwrap_or_else(|| panic!("{screen_uri}"))
			.to_owned();
		let screen = self.get(&screen_uri).await;
		assert_eq!(screen.status, StatusCode::OK, "{}", screen.text);
		let form = encode(&[
			("csrf_token", screen.hidden("csrf_token")),
			("sid", screen.hidden("sid")),
			("request", screen.hidden("request")),
		]);
		let done = self
			.send(Method::POST, "/signin/logout/confirm", Some(form))
			.await;
		assert_eq!(done.status, StatusCode::OK, "{}", done.text);
		assert_eq!(done.refresh(), format!("/logout/resume/{id}"));
		self.get(&format!("/logout/resume/{id}")).await
	}
}

fn claims(jwt: &str) -> Value {
	let payload = jwt.split('.').nth(1).unwrap();
	serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap()
}

impl App {
	async fn token(&self, client: &Registered, pairs: &[(&str, &str)]) -> Reply {
		post_form(&self.router, "/token", &client.basic(), pairs).await
	}

	async fn exchange(&self, code: &str) -> Reply {
		self.token(
			&self.web,
			&[
				("grant_type", "authorization_code"),
				("code", code),
				("redirect_uri", CB),
				("code_verifier", VERIFIER),
			],
		)
		.await
	}

	async fn introspect(&self, token: &str) -> Value {
		let reply = post_form(
			&self.router,
			"/introspect",
			&self.api.basic(),
			&[("token", token)],
		)
		.await;
		assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
		reply.json()
	}

	async fn userinfo(&self, token: &str) -> Reply {
		let bearer = format!("Bearer {token}");
		send(
			&self.router,
			Method::GET,
			"/userinfo",
			&[("authorization", &bearer)],
			String::new(),
		)
		.await
	}

	/// The access token of an administrator that signed in with `mfa`.
	async fn administrator(&self) -> &str {
		self.administrator
			.get_or_init(|| async {
				let mut browser = Browser::new(&self.router);
				let code = browser.sign_in_administrator(self).await;
				let tokens = self
					.token(
						&self.console,
						&[
							("grant_type", "authorization_code"),
							("code", &code),
							("redirect_uri", CB),
							("code_verifier", VERIFIER),
						],
					)
					.await;
				assert_eq!(tokens.status, StatusCode::OK, "{}", tokens.text);
				tokens.json()["access_token"].as_str().unwrap().to_owned()
			})
			.await
	}

	async fn admin(&self, uri: &str) -> Value {
		let bearer = format!("Bearer {}", self.administrator().await);
		let reply = send(
			&self.router,
			Method::GET,
			uri,
			&[("authorization", &bearer)],
			String::new(),
		)
		.await;
		assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
		reply.json()
	}

	async fn stream(&self, token: &str, method: Method, uri: &str, body: &str) -> Reply {
		let bearer = format!("Bearer {token}");
		send(
			&self.router,
			method,
			uri,
			&[("authorization", &bearer)],
			body.to_owned(),
		)
		.await
	}

	/// Delivers what the outbox of `authorization` holds to the central copy.
	async fn relay(&self) {
		let relay = self.authorization.as_ref().expect("enabled").outbox_relay();
		while relay.poll_once().await.expect("relay").progress() {}
	}

	/// An operation of the administrator on a client of the registry.
	async fn admin_client(&self, client_id: &str, action: &str) {
		let bearer = format!("Bearer {}", self.administrator().await);
		let reply = send(
			&self.router,
			Method::POST,
			&format!("/admin/clients/{client_id}/{action}"),
			&[("authorization", &bearer)],
			String::new(),
		)
		.await;
		assert_eq!(reply.status, StatusCode::OK, "{action}: {}", reply.text);
	}

	/// Delivers what the outbox of `client-registry` holds.
	async fn relay_registry(&self) {
		while self
			.registry_relay
			.poll_once()
			.await
			.expect("relay")
			.progress()
		{}
	}

	/// Gives the administrator role to an account.
	async fn grant_admin(&self, sub: &str) {
		let id = AccountId::restore(sub).unwrap();
		let mut tx = self.identity.adapters.unit_of_work.begin().await.unwrap();
		let base = tx.accounts().find_by_id(&id).await.unwrap().unwrap();
		let account = Account::restore(RestoredAccount {
			id: base.id().clone(),
			state: base.state(),
			origin: base.origin(),
			email_verified: base.email_verified(),
			admin_role: AdminRole::Granted,
			profile: base.profile().clone(),
			password_hash: base.password_hash().clone(),
			terms: base.terms().clone(),
			deletion: None,
			created_at: base.created_at(),
			updated_at: base.updated_at(),
			password_changed_at: None,
		});
		tx.accounts().save(&account).await.unwrap();
		tx.commit().await.unwrap();
	}

	/// The status of the stream of a client, if it has one.
	async fn stream_status(&self, client_id: &str) -> Option<StreamStatus> {
		let id = StreamClientId::parse(client_id).unwrap();
		let mut tx = self.audit.adapters.unit_of_work.begin().await.unwrap();
		let stream = tx.streams().lock_by_client(&id).await.unwrap();
		stream.map(|stream| stream.status())
	}

	async fn block_ip(&self) {
		let at = Timestamp::from_epoch_secs(
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_secs() as i64,
		);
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

/// FR-108, FR-030 of `key-management`.
async fn check_discovery(app: &App) {
	let reply = send(
		&app.router,
		Method::GET,
		"/.well-known/openid-configuration",
		&[],
		String::new(),
	)
	.await;
	assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
	let document = reply.json();
	let at = |path: &str| json!(format!("{ISSUER}{path}"));
	for (field, expected) in [
		("issuer", json!(ISSUER)),
		("authorization_endpoint", at("/authorize")),
		("token_endpoint", at("/token")),
		("userinfo_endpoint", at("/userinfo")),
		("revocation_endpoint", at("/revoke")),
		("introspection_endpoint", at("/introspect")),
		("end_session_endpoint", at("/logout")),
		("response_types_supported", json!(["code"])),
		("response_modes_supported", json!(["query"])),
		(
			"grant_types_supported",
			json!(["authorization_code", "refresh_token", "client_credentials"]),
		),
		("code_challenge_methods_supported", json!(["S256"])),
		(
			"token_endpoint_auth_methods_supported",
			json!([
				"none",
				"client_secret_basic",
				"client_secret_post",
				"private_key_jwt"
			]),
		),
		(
			"revocation_endpoint_auth_methods_supported",
			json!([
				"none",
				"client_secret_basic",
				"client_secret_post",
				"private_key_jwt"
			]),
		),
		(
			"introspection_endpoint_auth_methods_supported",
			json!([
				"client_secret_basic",
				"client_secret_post",
				"private_key_jwt"
			]),
		),
		("subject_types_supported", json!(["public"])),
		("claims_parameter_supported", json!(true)),
		("request_parameter_supported", json!(true)),
		("request_uri_parameter_supported", json!(false)),
		("acr_values_supported", json!(["pwd", "mfa"])),
		(
			"prompt_values_supported",
			json!(["none", "login", "consent", "select_account", "create"]),
		),
		(
			"authorization_response_iss_parameter_supported",
			json!(true),
		),
	] {
		assert_eq!(document[field], expected, "{field}");
	}
	for (field, value) in [
		("scopes_supported", "offline_access"),
		("claims_supported", "email_verified"),
	] {
		assert!(
			document[field]
				.as_array()
				.is_some_and(|list| list.contains(&json!(value))),
			"{field}"
		);
	}
}

/// The whole life of the tokens of one user, through the composed app.
async fn end_to_end(app: &App) {
	check_discovery(app).await;
	let mut browser = Browser::new(&app.router);
	let code = browser.sign_in(&app.web.id).await;
	let tokens = app.exchange(&code).await;
	assert_eq!(tokens.status, StatusCode::OK, "{}", tokens.text);
	let tokens = tokens.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let id_token = tokens["id_token"].as_str().unwrap().to_owned();
	let sub = claims(&access)["sub"].as_str().unwrap().to_owned();

	let info = app.userinfo(&access).await;
	assert_eq!(info.status, StatusCode::OK, "{}", info.text);
	assert_eq!(info.json()["sub"], sub.as_str());
	assert_eq!(info.json()["email"], EMAIL);

	// FR-119: the administration API is mounted; a user that is not an
	// administrator is refused.
	let bearer = format!("Bearer {access}");
	let refused = send(
		&app.router,
		Method::GET,
		&format!("/admin/tokens?client_id={}", app.web.id),
		&[("authorization", &bearer)],
		String::new(),
	)
	.await;
	assert!(
		[StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&refused.status),
		"{}: {}",
		refused.status,
		refused.text
	);

	// BR-015: audit-and-security knows the client holds something of the user.
	let holders = app
		.audit
		.adapters
		.membership
		.clients_of(&Subject::parse(&sub).unwrap())
		.await
		.unwrap();
	assert_eq!(
		holders.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
		[app.web.id.as_str()]
	);

	let refreshed = app
		.token(
			&app.web,
			&[
				("grant_type", "refresh_token"),
				("refresh_token", tokens["refresh_token"].as_str().unwrap()),
			],
		)
		.await;
	assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
	let refreshed = refreshed.json();
	let second = refreshed["access_token"].as_str().unwrap().to_owned();
	let refresh = refreshed["refresh_token"].as_str().unwrap().to_owned();

	let active = app.introspect(&second).await;
	assert_eq!(active["active"], true, "{active}");
	assert_eq!(active["sub"], sub.as_str());

	// FR-037: the streams API takes a `client_credentials` token with
	// `ssf.manage`, checked by introspection.
	let machine = app
		.token(
			&app.web,
			&[
				("grant_type", "client_credentials"),
				("scope", "ssf.manage"),
			],
		)
		.await;
	assert_eq!(machine.status, StatusCode::OK, "{}", machine.text);
	let machine = machine.json()["access_token"].as_str().unwrap().to_owned();
	let body = json!({"delivery": {"method": "poll"}, "events_requested": [SIGNAL]}).to_string();
	let of_a_user = app
		.stream(&second, Method::POST, "/ssf/stream", &body)
		.await;
	assert_eq!(
		of_a_user.status,
		StatusCode::UNAUTHORIZED,
		"{}",
		of_a_user.text
	);
	let created = app
		.stream(&machine, Method::POST, "/ssf/stream", &body)
		.await;
	assert!(created.status.is_success(), "{}", created.text);

	// RFC 7009.
	let revoked = post_form(
		&app.router,
		"/revoke",
		&app.web.basic(),
		&[("token", &access)],
	)
	.await;
	assert_eq!(revoked.status, StatusCode::OK, "{}", revoked.text);
	assert_eq!(app.introspect(&access).await, json!({"active": false}));
	assert_eq!(app.userinfo(&access).await.status, StatusCode::UNAUTHORIZED);

	let back = browser.log_out(&app.web.id, &id_token).await;
	assert_eq!(back.status, StatusCode::SEE_OTHER, "{}", back.text);
	assert_eq!(back.location(), format!("{BYE}?state=bye-1"));
	assert_eq!(app.introspect(&second).await, json!({"active": false}));
	let dead = app
		.token(
			&app.web,
			&[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
		)
		.await;
	assert_eq!(dead.status, StatusCode::BAD_REQUEST, "{}", dead.text);
	assert_eq!(dead.json()["error"], "invalid_grant");

	// A reused code is rejected and published (FR-012 of audit).
	let reused = app.exchange(&code).await;
	assert_eq!(reused.status, StatusCode::BAD_REQUEST, "{}", reused.text);

	app.relay().await;
	let events = app.admin("/admin/security-events").await.to_string();
	for kind in [
		"tokens_revoked_client_request",
		"tokens_revoked_logout",
		"code_reuse",
	] {
		assert!(events.contains(kind), "{kind}: {events}");
	}
	let alerts = app.admin("/admin/alerts").await.to_string();
	assert!(alerts.contains("credential_reuse"), "{alerts}");

	// NFR-004: no credential of the run in the central copy, the alerts or the
	// administration answers.
	let listed = app.admin("/admin/security-events").await.to_string();
	for value in [
		code.as_str(),
		&access,
		&second,
		&id_token,
		&refresh,
		&machine,
		&app.web.secret,
		VERIFIER,
	] {
		assert!(!listed.contains(value), "a credential in the central copy");
		assert!(!alerts.contains(value), "a credential in the alerts");
	}

	// FR-052: the closed session reaches the receiver as a signed SET.
	let polled = app.stream(&machine, Method::POST, "/ssf/poll", "{}").await;
	assert_eq!(polled.status, StatusCode::OK, "{}", polled.text);
	let sets = polled.json()["sets"].clone();
	let sets = sets.as_object().expect("sets");
	assert!(!sets.is_empty(), "no SET: {events}");
	for set in sets.values() {
		let set = claims(set.as_str().unwrap());
		assert_eq!(set["aud"], app.web.id.as_str(), "{set}");
		assert!(set["events"][SIGNAL].is_object(), "{set}");
	}
}

/// The background tasks start and stop.
async fn background(app: &App) {
	let authorization = app.authorization.as_ref().expect("enabled");
	let relay = authorization.spawn_outbox_relay(Duration::from_millis(5));
	let maintenance = authorization.spawn_background();
	let report = authorization.suspension_sweep().run().await.expect("sweep");
	assert_eq!(report.failed, 0);
	relay.shutdown().await;
	maintenance.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_composed_app_serves_the_whole_flow_in_memory() {
	let app = compose(None, true).await;
	end_to_end(&app).await;
	background(&app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_composed_app_serves_the_whole_flow_on_postgresql() {
	on_own_database("the whole flow", |url| async move {
		let app = compose(Some(url), true).await;
		end_to_end(&app).await;
		background(&app).await;
	})
	.await;
}

/// Runs `flow` in a database of its own (the contexts use their real schema
/// names), dropped even if the flow panics.
async fn on_own_database<F>(what: &str, flow: impl FnOnce(String) -> F)
where
	F: Future<Output = ()> + Send + 'static,
{
	let _ = dotenvy::from_filename(".env.local");
	let Some(url) = std::env::var("TEST_DATABASE_URL")
		.ok()
		.filter(|url| !url.is_empty())
	else {
		eprintln!("SKIPPED: authz_app on PostgreSQL ({what}): TEST_DATABASE_URL is not set");
		return;
	};
	let mut random = [0_u8; 8];
	getrandom::fill(&mut random).unwrap();
	let name = format!("idp_e2e_{:016x}", u64::from_be_bytes(random));
	let server = Database::connect(url.as_str())
		.await
		.map_err(|_| "cannot connect")
		.unwrap();
	server
		.execute_unprepared(&format!("CREATE DATABASE {name}"))
		.await
		.expect("the test role needs CREATEDB");
	let mut own = Url::parse(&url).expect("a URL");
	own.set_path(&name);
	let outcome = tokio::spawn(flow(own.to_string())).await;
	server
		.execute_unprepared(&format!("DROP DATABASE {name} WITH (FORCE)"))
		.await
		.expect("drop the database of the test");
	outcome.expect(what);
}

/// Holds `table` locked, so whoever reads it gets no answer: a dependency
/// that stalls, through the real adapters.
async fn stall(server: &DatabaseConnection, table: &str) -> DatabaseTransaction {
	let lock = server.begin().await.expect("a transaction");
	lock.execute_unprepared(&format!("LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"))
		.await
		.expect("the lock");
	lock
}

/// The answer of a request that must not wait for a stalled dependency.
async fn answered(what: &str, call: impl Future<Output = Reply>) -> Reply {
	tokio::time::timeout(STALL_LIMIT, call)
		.await
		.unwrap_or_else(|_| panic!("{what}: no answer while the dependency stalls"))
}

fn assert_unavailable(what: &str, reply: &Reply) {
	assert_eq!(
		reply.status,
		StatusCode::SERVICE_UNAVAILABLE,
		"{what}: {}",
		reply.text
	);
	assert_eq!(reply.json()["error"], "temporarily_unavailable", "{what}");
}

const CLIENTS: &str = "idp_client_registry.clients";
const ACCOUNTS: &str = "idp_identity_and_accounts.accounts";
const KEYS: &str = "idp_key_management.keys";
const SESSIONS: &str = "idp_authentication.sessions";

/// US-022, FR-120, FR-121, BR-027: a dependency that never answers is given up
/// on, and neither the code nor the refresh token is spent.
async fn stalled_dependencies(app: &App, server: &DatabaseConnection) {
	let mut browser = Browser::new(&app.router);
	let code = browser.sign_in(&app.web.id).await;

	// Before the client and its URI are trusted: the page (FR-121).
	let lock = stall(server, CLIENTS).await;
	let query = encode(&[("client_id", &app.web.id), ("redirect_uri", CB)]);
	let page = answered(
		"/authorize",
		send(
			&app.router,
			Method::GET,
			&format!("/authorize?{query}"),
			&[],
			String::new(),
		),
	)
	.await;
	assert_eq!(
		page.status,
		StatusCode::SERVICE_UNAVAILABLE,
		"{}",
		page.text
	);
	assert!(page.location().is_empty());
	assert_unavailable(
		"client-registry",
		&answered("/token", app.exchange(&code)).await,
	);
	lock.rollback().await.unwrap();

	for table in [ACCOUNTS, KEYS] {
		let lock = stall(server, table).await;
		assert_unavailable(table, &answered(table, app.exchange(&code)).await);
		lock.rollback().await.unwrap();
	}
	let tokens = app.exchange(&code).await;
	assert_eq!(
		tokens.status,
		StatusCode::OK,
		"the code was spent: {}",
		tokens.text
	);
	let tokens = tokens.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
	let rotate = [("grant_type", "refresh_token"), ("refresh_token", &refresh)];

	for table in [CLIENTS, ACCOUNTS, KEYS] {
		let lock = stall(server, table).await;
		assert_unavailable(table, &answered(table, app.token(&app.web, &rotate)).await);
		assert_unavailable(table, &answered(table, app.userinfo(&access)).await);
		lock.rollback().await.unwrap();
	}
	for table in [CLIENTS, KEYS] {
		let lock = stall(server, table).await;
		let revoke = [("token", access.as_str())];
		let auth = app.web.basic();
		let revoked = answered(table, post_form(&app.router, "/revoke", &auth, &revoke)).await;
		assert_unavailable(table, &revoked);
		let auth = app.api.basic();
		let asked = answered(table, post_form(&app.router, "/introspect", &auth, &revoke)).await;
		assert_unavailable(table, &asked);
		lock.rollback().await.unwrap();
	}
	assert_eq!(app.introspect(&access).await["active"], true);
	let rotated = app.token(&app.web, &rotate).await;
	assert_eq!(
		rotated.status,
		StatusCode::OK,
		"the refresh token was spent: {}",
		rotated.text
	);

	// On the way back the URI is validated: redirect with the error.
	for table in [CLIENTS, ACCOUNTS, SESSIONS] {
		let answer = stalled_return(app, server, table).await;
		assert_eq!(
			answer.param("error").as_deref(),
			Some("temporarily_unavailable"),
			"{table}: {}",
			answer.text
		);
		assert_eq!(answer.param("state").as_deref(), Some("xyz"));
		assert_eq!(answer.param("code"), None);
	}
}

/// Signs in and stalls `table` just before the browser comes back.
async fn stalled_return(app: &App, server: &DatabaseConnection, table: &str) -> Reply {
	let mut browser = Browser::new(&app.router);
	let back = browser.until_return(&app.web.id).await;
	let lock = stall(server, table).await;
	let answer = answered(table, browser.get(&back)).await;
	lock.rollback().await.unwrap();
	answer
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_dependency_fails_closed_on_postgresql() {
	on_own_database("stalls", |url| async move {
		let server = Database::connect(url.as_str())
			.await
			.map_err(|_| "cannot connect")
			.unwrap();
		let app = compose(Some(url), true).await;
		stalled_dependencies(&app, &server).await;
	})
	.await;
}

/// US-024 of `client-registry` (FR-102, FR-103): every published operation
/// reaches the central copy, and the lifecycle of the client its stream.
async fn client_lifecycle(app: &App) {
	let id = app.web.id.as_str();
	let machine = app
		.token(
			&app.web,
			&[
				("grant_type", "client_credentials"),
				("scope", "ssf.manage"),
			],
		)
		.await;
	assert_eq!(machine.status, StatusCode::OK, "{}", machine.text);
	let machine = machine.json()["access_token"].as_str().unwrap().to_owned();
	let body = json!({
		"delivery": {"method": "urn:ietf:rfc:8936"},
		"events_requested": [SIGNAL],
	})
	.to_string();
	let created = app
		.stream(&machine, Method::POST, "/ssf/stream", &body)
		.await;
	assert!(created.status.is_success(), "{}", created.text);

	app.admin_client(id, "suspend").await;
	app.relay_registry().await;
	assert_eq!(app.stream_status(id).await, Some(StreamStatus::Paused));
	app.admin_client(id, "reactivate").await;
	app.relay_registry().await;
	assert_eq!(app.stream_status(id).await, Some(StreamStatus::Enabled));
	app.admin_client(id, "demote").await;
	app.admin_client(id, "promote").await;
	app.admin_client(id, "rotate-secret").await;
	app.admin_client(id, "revoke").await;
	app.relay_registry().await;
	assert_eq!(app.stream_status(id).await, None);

	let events = app.admin("/admin/security-events").await;
	let mut copied: Vec<&str> = events["events"]
		.as_array()
		.unwrap_or_else(|| panic!("{events}"))
		.iter()
		.filter(|event| event["client_id"] == id)
		.filter(|event| event["source_context"] == "client-registry")
		.map(|event| {
			event["event_type"]
				.as_str()
				.unwrap_or_else(|| panic!("{event}"))
		})
		.collect();
	copied.sort_unstable();
	assert_eq!(
		copied,
		[
			"client_demoted",
			"client_promoted",
			// The registration of the test promotes it too.
			"client_promoted",
			"client_reactivated",
			"client_revoked",
			"client_secret_rotated",
			"client_suspended",
		]
	);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lifecycle_of_a_client_reaches_audit_and_security_in_memory() {
	client_lifecycle(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lifecycle_of_a_client_reaches_audit_and_security_on_postgresql() {
	on_own_database("the client lifecycle", |url| async move {
		client_lifecycle(&compose(Some(url), true).await).await;
	})
	.await;
}

// US-024 of `client-registry` (FR-104, BR-024): only the registration endpoint
// refuses a blocked IP.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_cannot_register_a_client() {
	let app = compose(None, true).await;
	// Signs in before the block, that also refuses the sign-in.
	app.administrator().await;
	app.block_ip().await;
	let body = json!({
		"application_type": "web",
		"redirect_uris": [CB],
		"token_endpoint_auth_method": "client_secret_basic",
	})
	.to_string();
	let before = app.admin("/admin/clients").await;
	let reply = send(
		&app.router,
		Method::POST,
		"/register",
		&[("content-type", "application/json")],
		body,
	)
	.await;
	assert_eq!(
		reply.status,
		StatusCode::TOO_MANY_REQUESTS,
		"{}",
		reply.text
	);
	assert!(reply.headers.contains_key(header::RETRY_AFTER));
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(app.admin("/admin/clients").await, before);
	let other_method = send(&app.router, Method::GET, "/register", &[], String::new()).await;
	assert_eq!(other_method.status, StatusCode::METHOD_NOT_ALLOWED);
	let own = send(
		&app.router,
		Method::GET,
		&format!("/register/{}", app.web.id),
		&[],
		String::new(),
	)
	.await;
	assert_eq!(own.status, StatusCode::UNAUTHORIZED, "{}", own.text);
}

// FR-070, FR-096 of `client-registry`: an access token of this Identity
// Provider operates its administration API only for an administrator with
// `mfa`.
#[tokio::test(flavor = "multi_thread")]
async fn an_access_token_identifies_who_operates_the_client_registry() {
	let app = compose(None, true).await;
	let mut browser = Browser::new(&app.router);
	let code = browser.sign_in(&app.web.id).await;
	let tokens = app.exchange(&code).await.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let bearer = format!("Bearer {access}");
	let suspend = async || {
		send(
			&app.router,
			Method::POST,
			&format!("/admin/clients/{}/suspend", app.api.id),
			&[("authorization", &bearer)],
			String::new(),
		)
		.await
	};
	let refused = suspend().await;
	assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
	assert_eq!(refused.json()["error"], "forbidden");

	app.grant_admin(claims(&access)["sub"].as_str().unwrap())
		.await;
	let challenged = suspend().await;
	assert_eq!(
		challenged.status,
		StatusCode::UNAUTHORIZED,
		"{}",
		challenged.text
	);
	assert_eq!(
		challenged.json()["error"],
		"insufficient_user_authentication"
	);
	assert_eq!(
		challenged.headers[header::WWW_AUTHENTICATE],
		"Bearer error=\"insufficient_user_authentication\", acr_values=\"mfa\""
	);
	let detail = app.admin(&format!("/admin/clients/{}", app.api.id)).await;
	assert_eq!(detail["status"], "active");
}

/// One administration route of every context.
const ADMINISTRATION: [&str; 6] = [
	"/admin/clients",
	"/admin/keys",
	"/admin/security-events",
	"/admin/accounts/audit-events",
	"/admin/authn/audit-events",
	"/admin/consent/audit-events",
];

/// US-017 of `identity-and-accounts` (FR-062 to FR-064, FR-090): every
/// administration API asks for an active administrator with `mfa`, now.
async fn administration(app: &App) {
	let tokens = format!("/admin/tokens?client_id={}", app.web.id);
	let routes: Vec<&str> = ADMINISTRATION
		.into_iter()
		.chain([tokens.as_str()])
		.collect();
	let administrator = app.administrator().await;
	let mut browser = Browser::new(&app.router);
	let code = browser.sign_in(&app.web.id).await;
	let answer = app.exchange(&code).await.json();
	let person = answer["access_token"].as_str().unwrap();
	let ask = async |uri: &str, token: &str| {
		let bearer = format!("Bearer {token}");
		let headers = [("authorization", bearer.as_str())];
		send(&app.router, Method::GET, uri, &headers, String::new()).await
	};
	let refused = async |token: &str, status: StatusCode, error: &str| {
		for uri in routes.iter().copied() {
			let reply = ask(uri, token).await;
			assert_eq!(reply.status, status, "{uri}: {}", reply.text);
			assert_eq!(reply.json()["error"], error, "{uri}");
		}
	};
	for uri in routes.iter().copied() {
		let reply = ask(uri, administrator).await;
		assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
	}
	refused(ADMIN, StatusCode::UNAUTHORIZED, "unauthenticated").await;
	refused(person, StatusCode::FORBIDDEN, "forbidden").await;

	// FR-066: the administrator names another one, who signed in without `mfa`.
	let sub = claims(person)["sub"].as_str().unwrap().to_owned();
	let role = format!("/admin/accounts/{sub}/admin-role");
	let bearer = format!("Bearer {administrator}");
	let headers = [("authorization", bearer.as_str())];
	let change = async |method: Method| {
		send(&app.router, method, &role, &headers, String::new())
			.await
			.status
	};
	assert_eq!(change(Method::PUT).await, StatusCode::NO_CONTENT);
	refused(
		person,
		StatusCode::UNAUTHORIZED,
		"insufficient_user_authentication",
	)
	.await;
	// The role is checked on every request.
	assert_eq!(change(Method::DELETE).await, StatusCode::NO_CONTENT);
	refused(person, StatusCode::FORBIDDEN, "forbidden").await;

	// The audit names who did it, and audit-and-security receives the change.
	let own = claims(administrator)["sub"].as_str().unwrap().to_owned();
	let events = app
		.admin("/admin/accounts/audit-events?type=admin_role_granted")
		.await;
	assert_eq!(events["events"][0]["actor"]["id"], own.as_str(), "{events}");
	let relay = app.identity.outbox_relay();
	while relay.poll_once().await.expect("relay").progress() {}
	let copied = app.admin("/admin/security-events").await.to_string();
	assert!(copied.contains("admin_role_revoked"), "{copied}");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_administrator_with_mfa_operates_every_context_in_memory() {
	administration(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_administrator_with_mfa_operates_every_context_on_postgresql() {
	on_own_database("administration", |url| async {
		administration(&compose(Some(url), true).await).await;
	})
	.await;
}

/// US-014 and US-021 of `identity-and-accounts`, US-008 of `authentication`:
/// a removed account loses its sessions and its tokens, and the receivers of
/// its streams are told its state. Its erasure is in `consent.rs`.
async fn account_lifecycle(app: &App) {
	let machine = app
		.token(
			&app.web,
			&[
				("grant_type", "client_credentials"),
				("scope", "ssf.manage"),
			],
		)
		.await
		.json();
	let machine = machine["access_token"].as_str().unwrap().to_owned();
	let body = json!({
		"delivery": {"method": "urn:ietf:rfc:8936"},
		"events_requested": [DISABLED, ENABLED, PURGED],
	})
	.to_string();
	let created = app
		.stream(&machine, Method::POST, "/ssf/stream", &body)
		.await;
	assert!(created.status.is_success(), "{}", created.text);

	let mut browser = Browser::new(&app.router);
	let code = browser.sign_in(&app.web.id).await;
	let tokens = app.exchange(&code).await.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let sub = claims(&access)["sub"].as_str().unwrap().to_owned();
	assert_eq!(app.introspect(&access).await["active"], true);

	let bearer = format!("Bearer {}", app.administrator().await);
	let act = async |method: Method, action: &str| {
		let uri = format!("/admin/accounts/{sub}{action}");
		let headers = [("authorization", bearer.as_str())];
		let reply = send(&app.router, method, &uri, &headers, String::new()).await;
		assert_eq!(reply.status, StatusCode::OK, "{action}: {}", reply.text);
		reply.json()["state"].as_str().unwrap().to_owned()
	};
	let deliver = async || {
		let relay = app.identity.outbox_relay();
		while relay.poll_once().await.expect("relay").progress() {}
		app.relay().await;
	};

	assert_eq!(act(Method::POST, "/deactivate").await, "deactivated");
	deliver().await;
	assert_eq!(app.introspect(&access).await, json!({"active": false}));
	// No session is left: the browser is asked to sign in again.
	let asked = [("scope", "openid")];
	let id = browser.authorize(&app.web.id, &asked).await;
	let screen = browser.get(&format!("/signin/requests/{id}")).await;
	assert!(screen.text.contains("name=\"password\""), "{}", screen.text);

	// The revocation carries the state, so the receiver learns it (FR-054).
	let signals = async || {
		let polled = app.stream(&machine, Method::POST, "/ssf/poll", "{}").await;
		assert_eq!(polled.status, StatusCode::OK, "{}", polled.text);
		let mut kinds: Vec<String> = polled.json()["sets"]
			.as_object()
			.expect("sets")
			.values()
			.flat_map(|set| {
				let set = claims(set.as_str().unwrap());
				let events = set["events"].as_object().unwrap();
				events.keys().cloned().collect::<Vec<_>>()
			})
			.collect();
		kinds.sort();
		kinds
	};
	assert_eq!(signals().await, [DISABLED]);

	assert_eq!(act(Method::POST, "/reactivate").await, "active");
	deliver().await;
	let code = browser.sign_in(&app.web.id).await;
	let tokens = app.exchange(&code).await.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	assert_eq!(app.introspect(&access).await["active"], true);

	assert_eq!(act(Method::DELETE, "").await, "pending_deletion");
	deliver().await;
	assert_eq!(app.introspect(&access).await, json!({"active": false}));
	assert_eq!(act(Method::POST, "/cancel-deletion").await, "active");
	deliver().await;

	// FR-054 and FR-087 of `audit-and-security`: erased, whoever had its tokens is told,
	// although there is nothing left to revoke.
	assert_eq!(act(Method::DELETE, "").await, "pending_deletion");
	deliver().await;
	app.identity_clock.advance_secs(30 * 86_400);
	let erase = app.identity.adapters.erase_due_accounts();
	assert_eq!(erase.run_once().await.unwrap(), 1);
	deliver().await;
	assert_eq!(signals().await, [DISABLED, DISABLED, PURGED]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_account_loses_its_sessions_and_tokens_in_memory() {
	account_lifecycle(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_account_loses_its_sessions_and_tokens_on_postgresql() {
	on_own_database("account lifecycle", |url| async {
		account_lifecycle(&compose(Some(url), true).await).await;
	})
	.await;
}

// FR-142, FR-143, FR-144
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_cannot_use_the_token_endpoint() {
	let app = compose(None, true).await;
	app.block_ip().await;
	let reply = app
		.token(&app.web, &[("grant_type", "client_credentials")])
		.await;
	assert_eq!(
		reply.status,
		StatusCode::TOO_MANY_REQUESTS,
		"{}",
		reply.text
	);
	assert!(reply.headers.contains_key(header::RETRY_AFTER));
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert!(
		reply
			.headers
			.contains_key(header::STRICT_TRANSPORT_SECURITY)
	);
}

// FR-144, BR-033: every route, refusals included.
#[tokio::test(flavor = "multi_thread")]
async fn every_route_carries_the_common_headers() {
	let app = compose(None, true).await;
	for uri in [
		"/authorize",
		"/authorize/resume/x",
		"/authorize/consent/x",
		"/token",
		"/userinfo",
		"/revoke",
		"/introspect",
		"/logout",
		"/logout/resume/x",
		"/admin/tokens",
		"/admin/tokens/revoke",
		"/consent/requests/x",
		"/consent/style.css",
		"/account",
		"/account/style.css",
		"/account/callback",
		"/account/deletion/cancel",
		"/consent/grants",
		"/consent/grants/x",
		"/admin/consent/grants",
		"/admin/consent/grants/x/y",
		"/admin/consent/audit-events",
	] {
		for method in [Method::GET, Method::POST, Method::DELETE] {
			let reply = send(&app.router, method.clone(), uri, &[], String::new()).await;
			for name in [
				header::STRICT_TRANSPORT_SECURITY,
				header::X_CONTENT_TYPE_OPTIONS,
				header::REFERRER_POLICY,
				header::CONTENT_SECURITY_POLICY,
			] {
				assert!(
					reply.headers.contains_key(&name),
					"{method} {uri} {}: without {name}",
					reply.status
				);
			}
		}
	}
}

// Without the catalog the context does not exist: no route, no discovery field
// and the other contexts work as before.
#[tokio::test(flavor = "multi_thread")]
async fn without_resource_servers_the_context_stays_disabled() {
	let app = compose(None, false).await;
	assert!(app.authorization.is_none());
	for uri in ["/authorize", "/token", "/userinfo", "/admin/tokens"] {
		let reply = send(&app.router, Method::GET, uri, &[], String::new()).await;
		assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
	}
	let discovery = send(
		&app.router,
		Method::GET,
		"/.well-known/openid-configuration",
		&[],
		String::new(),
	)
	.await;
	assert_eq!(discovery.status, StatusCode::OK, "{}", discovery.text);
	assert!(discovery.json().get("authorization_endpoint").is_none());
	// Unused here, kept alive by the composition.
	let _ = (&app.identity, &app.authentication, &app.key_management);
}
