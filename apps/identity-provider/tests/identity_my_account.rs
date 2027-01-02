//! «Mi cuenta» (US-006 to US-009): its pages over the real use cases. The
//! OpenID Connect client and `consent-and-grants` are fakes here; the real ones
//! are in `authz_app/account_pages.rs`. Run always against memory and, with
//! `TEST_DATABASE_URL`, against PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD, T0};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::application::CredentialsOutcome;
use identity_provider::identity_and_accounts::application::ports::{
	AccountSignIn, AuditEventFilter, ConnectedApplication, ConnectedApplications, EmailContent,
	PageSession, RedeemError, SignInAttempt,
};
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountOrigin, AccountState, AdminRole, Email, SecretText, SubmitOutcome,
};
use identity_provider::identity_and_accounts::interface::http::pages::{
	AccountPagesPorts, AccountPagesState, SESSION_COOKIE, build_account_pages_router,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

const ISSUER: &str = "https://idp.yimall.co";
const ANA: &str = "ana@yimall.co";
const LUIS: &str = "luis@yimall.co";
const NEW: &str = "ana@nuevo.co";
const NEW_PASSWORD: &str = "Ruta#Nueva26";
const DAY: i64 = 86_400;

/// The token is `<sub>~<auth_time>~<mfa>`; `closed` ones are not active.
#[derive(Default)]
struct FakeSignIn {
	down: Mutex<bool>,
}

#[async_trait]
impl AccountSignIn for FakeSignIn {
	fn authorization_location(&self, attempt: &SignInAttempt) -> String {
		format!(
			"/authorize?recent={}&mfa={}",
			attempt.recent, attempt.second_factor
		)
	}

	async fn redeem(
		&self,
		_: &str,
		_: &str,
		_: &str,
		_: Option<IpAddr>,
	) -> Result<SecretText, RedeemError> {
		Err(RedeemError::Unavailable)
	}

	async fn session(&self, token: &SecretText) -> Result<Option<PageSession>, DomainError> {
		if *self.down.lock().unwrap() {
			return Err(DomainError::unavailable("down"));
		}
		let mut parts = token.expose().split('~');
		let (Some(sub), Some(at), Some(mfa)) = (parts.next(), parts.next(), parts.next()) else {
			return Ok(None);
		};
		Ok(Some(PageSession {
			sub: AccountId::restore(sub).unwrap(),
			auth_time: Timestamp::from_epoch_secs(at.parse().unwrap()),
			second_factor: mfa == "mfa",
		}))
	}
}

#[derive(Default)]
struct FakeApplications {
	down: Mutex<bool>,
	known: Mutex<Vec<ConnectedApplication>>,
}

#[async_trait]
impl ConnectedApplications for FakeApplications {
	async fn list(&self, _: &SecretText) -> Result<(Vec<ConnectedApplication>, bool), DomainError> {
		if *self.down.lock().unwrap() {
			return Err(DomainError::unavailable("down"));
		}
		Ok((self.known.lock().unwrap().clone(), false))
	}

	async fn revoke(
		&self,
		_: &SecretText,
		client_id: &str,
		_: Option<IpAddr>,
	) -> Result<(), DomainError> {
		if *self.down.lock().unwrap() {
			return Err(DomainError::unavailable("down"));
		}
		self.known
			.lock()
			.unwrap()
			.retain(|app| app.client_id != client_id);
		Ok(())
	}
}

struct Page {
	status: StatusCode,
	location: String,
	cookies: Vec<String>,
	text: String,
}

impl Page {
	fn hidden(&self, name: &str) -> String {
		let tag = format!("name=\"{name}\" value=\"");
		let start = self.text.find(&tag).expect("the field") + tag.len();
		let end = start + self.text[start..].find('"').unwrap();
		self.text[start..end].to_owned()
	}

	#[track_caller]
	fn shows(&self, status: StatusCode, text: &str) {
		assert_eq!(self.status, status, "{}", self.text);
		assert!(self.text.contains(text), "«{text}» is not in {}", self.text);
	}

	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or_default()
	}

	#[track_caller]
	fn fails(&self, status: StatusCode, error: &str) {
		assert_eq!(self.status, status, "{}", self.text);
		assert_eq!(self.json()["error"], error, "{}", self.text);
	}

	#[track_caller]
	fn goes(&self, location: &str) {
		assert_eq!(self.status, StatusCode::SEE_OTHER, "{}", self.text);
		assert_eq!(self.location, location);
	}
}

struct Site {
	h: Harness,
	router: Router,
	sign_in: Arc<FakeSignIn>,
	applications: Arc<FakeApplications>,
}

/// An open session of an account.
#[derive(Clone)]
struct Session(String);

impl Site {
	fn new(h: Harness) -> Self {
		let sign_in = Arc::new(FakeSignIn::default());
		let applications = Arc::new(FakeApplications::default());
		let router = build_account_pages_router(AccountPagesState::new(
			AccountPagesPorts {
				my_account: h
					.adapters
					.my_account(format!("{ISSUER}/account/deletion/cancel")),
				sign_in: sign_in.clone(),
				applications: applications.clone(),
				factors: h.adapters.list_second_factors(),
				clock: h.adapters.clock.clone(),
			},
			ISSUER,
		));
		Self {
			h,
			router,
			sign_in,
			applications,
		}
	}

	async fn account(&self, email: &str, role: AdminRole) -> AccountId {
		self.h
			.seed_credentials(email, PASSWORD, AccountState::Active, role)
			.await
			.id()
			.clone()
	}

	/// Ana with a session opened now.
	async fn ana(&self) -> (AccountId, Session) {
		let sub = self.account(ANA, AdminRole::NotGranted).await;
		let session = self.session(&sub);
		(sub, session)
	}

	fn session(&self, sub: &AccountId) -> Session {
		let now = self.h.adapters.clock.now().epoch_secs();
		Session(format!("{}~{now}~pwd", sub.as_str()))
	}

	async fn send(
		&self,
		method: Method,
		uri: &str,
		headers: &[(&str, &str)],
		body: String,
	) -> Page {
		let mut request = Request::builder().method(method).uri(uri);
		for (name, value) in headers {
			request = request.header(*name, *value);
		}
		let response = self
			.router
			.clone()
			.oneshot(request.body(Body::from(body)).unwrap())
			.await
			.unwrap();
		let status = response.status();
		let values = |name| {
			response
				.headers()
				.get_all(name)
				.iter()
				.map(|value| value.to_str().unwrap().to_owned())
				.collect::<Vec<_>>()
		};
		let (location, cookies) = (
			values(header::LOCATION).pop().unwrap_or_default(),
			values(header::SET_COOKIE),
		);
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		Page {
			status,
			location,
			cookies,
			text: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn get(&self, session: &Session, uri: &str) -> Page {
		let cookie = format!("{SESSION_COOKIE}={}", session.0);
		self.send(Method::GET, uri, &[("cookie", &cookie)], String::new())
			.await
	}

	async fn post_with(
		&self,
		session: &Session,
		uri: &str,
		origin: &str,
		fields: &[(&str, &str)],
	) -> Page {
		let cookie = format!("{SESSION_COOKIE}={}", session.0);
		let body = form_urlencoded::Serializer::new(String::new())
			.extend_pairs(fields.iter().copied())
			.finish();
		let headers = [
			("cookie", cookie.as_str()),
			("origin", origin),
			("content-type", "application/x-www-form-urlencoded"),
		];
		self.send(Method::POST, uri, &headers, body).await
	}

	/// Posts a form with the token that the home page gives to the session.
	async fn post(&self, session: &Session, uri: &str, fields: &[(&str, &str)]) -> Page {
		let csrf = self.get(session, "/account").await.hidden("csrf_token");
		let mut all = vec![("csrf_token", csrf.as_str())];
		all.extend_from_slice(fields);
		self.post_with(session, uri, ISSUER, &all).await
	}

	/// A JSON request of `identity-web`, with the token that the account gives.
	async fn call(&self, session: &Session, method: Method, uri: &str, body: Value) -> Page {
		let csrf = self.read(session).await["csrf_token"]
			.as_str()
			.unwrap_or_default()
			.to_owned();
		self.call_with(session, method, uri, ISSUER, &csrf, body)
			.await
	}

	async fn call_with(
		&self,
		session: &Session,
		method: Method,
		uri: &str,
		origin: &str,
		csrf: &str,
		body: Value,
	) -> Page {
		let cookie = format!("{SESSION_COOKIE}={}", session.0);
		let headers = [
			("cookie", cookie.as_str()),
			("origin", origin),
			("x-csrf-token", csrf),
			("content-type", "application/json"),
		];
		self.send(method, uri, &headers, body.to_string()).await
	}

	async fn read(&self, session: &Session) -> Value {
		self.get(session, "/accounts/me").await.json()
	}

	async fn ask_email(&self, session: &Session, email: &str) -> Page {
		self.post(session, "/account/email", &[("email", email)])
			.await
	}

	async fn confirm(&self, session: &Session, code: &str) -> Page {
		self.post(session, "/account/email/code", &[("code", code)])
			.await
	}

	/// What was emailed to an address: the codes of a change, and a name for
	/// every other message.
	fn mail(&self, email: &str) -> Vec<String> {
		self.h
			.mail
			.sent()
			.into_iter()
			.filter(|message| message.recipient.as_str() == email)
			.map(|message| match message.content {
				EmailContent::EmailChangeCode { code } => code.expose().to_owned(),
				EmailContent::EmailTakenNotice => "taken".to_owned(),
				EmailContent::EmailChangedNotice => "changed".to_owned(),
				EmailContent::OwnDeletionNotice { due_at, link } => {
					format!("{} {}", due_at.epoch_secs(), link.expose())
				}
				_ => "other".to_owned(),
			})
			.collect()
	}

	async fn accepts(&self, email: &str, password: &str) -> bool {
		let outcome = self
			.h
			.credentials
			.execute(email, &SecretText::new(password))
			.await
			.unwrap();
		!matches!(outcome, CredentialsOutcome::Rejected)
	}

	/// The kinds of the audit about an account, the oldest first.
	async fn audited(&self, sub: &AccountId) -> Vec<String> {
		let mut kinds: Vec<String> = self
			.h
			.adapters
			.audit_queries
			.search(
				&AuditEventFilter {
					subject: Some(sub.clone()),
					..AuditEventFilter::default()
				},
				1,
			)
			.await
			.unwrap()
			.events
			.into_iter()
			.map(|event| event.kind().as_str().to_owned())
			.filter(|kind| !kind.starts_with("credentials_"))
			.collect();
		kinds.reverse();
		kinds
	}

	async fn published(&self) -> Vec<String> {
		self.h
			.adapters
			.outbox
			.pending()
			.await
			.unwrap()
			.into_iter()
			.map(|pending| pending.message.event_type)
			.filter(|kind| !kind.starts_with("credentials_"))
			.collect()
	}
}

/// A code that is not `code`.
fn wrong(code: &str) -> &'static str {
	if code == "000000" { "000001" } else { "000000" }
}

mod flows {
	use super::*;

	// @FR-020 @FR-132 @FR-131
	pub async fn without_a_session_the_browser_signs_in(s: Site) {
		for uri in [
			"/account",
			"/account/email",
			"/account/password",
			"/account/deletion",
		] {
			let page = s.send(Method::GET, uri, &[], String::new()).await;
			page.goes("/authorize?recent=false&mfa=false");
			assert!(page.cookies[0].contains("HttpOnly; Secure; SameSite=Lax"));
		}
		let posted = s
			.post_with(&Session("nobody".into()), "/account/profile", ISSUER, &[])
			.await;
		posted.goes("/authorize?recent=false&mfa=false");
		let (_, session) = s.ana().await;
		*s.sign_in.down.lock().unwrap() = true;
		let page = s.get(&session, "/account").await;
		page.shows(StatusCode::SERVICE_UNAVAILABLE, "Inténtalo más tarde");
		assert!(!page.text.contains(ANA));
	}

	// @FR-021 @FR-022 @BR-002 @BR-016
	pub async fn a_person_sees_and_edits_only_their_data(s: Site) {
		let (sub, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		let page = s.get(&session, "/account").await;
		page.shows(StatusCode::OK, ANA);
		assert!(!page.text.contains(LUIS));

		let mut fields = vec![
			("given_name", "Ana María"),
			("family_name", "Gómez"),
			("birth_date", "1990-04-15"),
			("alias", "ana.gomez"),
			("phone", "+573001234567"),
		];
		s.post(&session, "/account/profile", &fields)
			.await
			.goes("/account?done=profile");
		let page = s.get(&session, "/account?done=profile").await;
		page.shows(StatusCode::OK, "Guardamos tus datos.");
		for (_, value) in &fields {
			assert!(page.text.contains(&format!("value=\"{value}\"")), "{value}");
		}
		// Saved again without a change: nothing to record.
		s.post(&session, "/account/profile", &fields).await;
		assert_eq!(s.audited(&sub).await, ["profile_updated"]);
		assert!(s.published().await.is_empty(), "local only");

		fields[4] = ("phone", "");
		s.post(&session, "/account/profile", &fields).await;
		let account = s.h.account(ANA).await.unwrap();
		assert!(account.profile().phone().is_none());
		assert!(account.profile().alias().is_some());
		let other = s.h.account(LUIS).await.unwrap();
		assert_eq!(other.profile().given_name().as_str(), "Ana");
	}

	// @FR-022 @FR-016
	pub async fn an_invalid_or_taken_value_changes_nothing(s: Site) {
		let (sub, session) = s.ana().await;
		s.h.seed(
			LUIS,
			Some("luis.r"),
			AccountState::Active,
			AccountOrigin::SelfRegistration,
		)
		.await;
		let edit = |given: &'static str, birth: &'static str, alias: &'static str| {
			[
				("given_name", given),
				("family_name", "Gómez"),
				("birth_date", birth),
				("alias", alias),
				("phone", ""),
			]
		};
		let refused = [
			(edit("", "1990-01-01", ""), "Este dato es obligatorio."),
			(edit("Eva", "2020-01-01", ""), "18 años"),
			(edit("Eva", "1990-01-01", "luis.r"), "ya está en uso"),
		];
		for (fields, problem) in refused {
			let page = s.post(&session, "/account/profile", &fields).await;
			page.shows(StatusCode::UNPROCESSABLE_ENTITY, problem);
			page.shows(StatusCode::UNPROCESSABLE_ENTITY, "aria-invalid=\"true\"");
		}
		// What was typed comes back escaped.
		let typed = edit("<b>\"", "1990-01-01", "luis.r");
		let page = s.post(&session, "/account/profile", &typed).await;
		page.shows(StatusCode::UNPROCESSABLE_ENTITY, "&lt;b&gt;&quot;");
		assert!(s.audited(&sub).await.is_empty());
	}

	// @NFR-011
	pub async fn a_form_of_another_site_or_session_is_refused(s: Site) {
		let (sub, session) = s.ana().await;
		let luis = s.account(LUIS, AdminRole::NotGranted).await;
		let other = s.get(&s.session(&luis), "/account").await;
		let other = other.hidden("csrf_token");
		let own = s.get(&session, "/account").await.hidden("csrf_token");
		for uri in [
			"/account/profile",
			"/account/email",
			"/account/email/code",
			"/account/email/resend",
			"/account/password",
			"/account/deletion",
			"/account/applications/revoke",
		] {
			for (origin, csrf) in [
				("https://evil.example", own.as_str()),
				("null", own.as_str()),
				(ISSUER, other.as_str()),
				(ISSUER, ""),
			] {
				let fields = [("csrf_token", csrf), ("password", NEW_PASSWORD)];
				let page = s.post_with(&session, uri, origin, &fields).await;
				assert_eq!(page.status, StatusCode::FORBIDDEN, "{uri} {origin}");
			}
		}
		assert!(s.audited(&sub).await.is_empty());
		assert!(s.accepts(ANA, PASSWORD).await);
	}

	// @FR-023 @BR-011
	pub async fn a_sensitive_operation_needs_a_recent_authentication(s: Site) {
		let (_, session) = s.ana().await;
		let csrf = s.get(&session, "/account").await.hidden("csrf_token");
		let pages = ["/account/email", "/account/password", "/account/deletion"];
		s.h.advance(300);
		for uri in pages {
			assert_eq!(s.get(&session, uri).await.status, StatusCode::OK, "{uri}");
		}
		s.h.advance(1);
		let fields = [
			("csrf_token", csrf.as_str()),
			("email", NEW),
			("password", NEW_PASSWORD),
		];
		for uri in pages {
			s.get(&session, uri)
				.await
				.goes("/authorize?recent=true&mfa=false");
			s.post_with(&session, uri, ISSUER, &fields)
				.await
				.goes("/authorize?recent=true&mfa=false");
		}
		assert!(s.mail(NEW).is_empty());
		assert!(s.accepts(ANA, PASSWORD).await);
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		// The data that are not sensitive are still shown.
		assert_eq!(s.get(&session, "/account").await.status, StatusCode::OK);
	}

	// @BR-011: with a factor, the password alone is not enough
	pub async fn a_sensitive_operation_needs_the_second_factor_of_the_account(s: Site) {
		let (sub, session) = s.ana().await;
		let factor = s.h.adapters.store_email_factor();
		factor.execute(&sub).await.unwrap();
		s.get(&session, "/account/password")
			.await
			.goes("/authorize?recent=true&mfa=true");
		let strong = Session(session.0.replace("~pwd", "~mfa"));
		let page = s.get(&strong, "/account/password").await;
		assert_eq!(page.status, StatusCode::OK);
	}

	// @FR-024 @FR-025 @FR-086 @BR-012
	pub async fn the_email_changes_once_its_code_is_confirmed(s: Site) {
		let (sub, session) = s.ana().await;
		s.ask_email(&session, NEW).await.goes("/account/email/code");
		s.get(&session, "/account/email/code")
			.await
			.shows(StatusCode::OK, NEW);
		assert!(s.h.account(NEW).await.is_none());
		let code = s.mail(NEW).pop().unwrap();
		s.confirm(&session, wrong(&code))
			.await
			.shows(StatusCode::UNPROCESSABLE_ENTITY, "no es válido");
		s.confirm(&session, &code).await.goes("/account?done=email");
		let account = s.h.account(NEW).await.unwrap();
		assert_eq!(account.id(), &sub);
		assert!(account.email_verified());
		assert!(s.h.account(ANA).await.is_none());
		assert_eq!(s.mail(ANA), ["changed"]);
		assert_eq!(s.audited(&sub).await, ["email_changed"]);
		assert_eq!(s.published().await, ["email_changed"]);
		// The code is used once.
		s.confirm(&session, &code).await.goes("/account/email");
	}

	// @FR-026 @BR-006
	pub async fn an_email_of_another_account_looks_the_same(s: Site) {
		let (sub, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		let asked = s.ask_email(&session, LUIS).await;
		asked.goes("/account/email/code");
		let taken = s.get(&session, "/account/email/code").await;
		assert_eq!(s.mail(LUIS), ["taken"]);
		for code in ["000000", "999999"] {
			s.confirm(&session, code)
				.await
				.shows(StatusCode::UNPROCESSABLE_ENTITY, "no es válido");
		}
		s.ask_email(&session, NEW).await;
		let free = s.get(&session, "/account/email/code").await;
		assert_eq!(taken.text.replace(LUIS, NEW), free.text);
		assert_eq!(s.h.account(ANA).await.unwrap().id(), &sub);
		assert!(s.audited(&sub).await.is_empty());
	}

	// @FR-101
	pub async fn an_email_taken_before_the_confirmation_is_refused(s: Site) {
		let (sub, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		let code = s.mail(NEW).pop().unwrap();
		s.account(NEW, AdminRole::NotGranted).await;
		s.confirm(&session, &code).await.shows(
			StatusCode::UNPROCESSABLE_ENTITY,
			"no se pudo cambiar el correo; inténtalo con otro",
		);
		assert_eq!(s.h.account(ANA).await.unwrap().id(), &sub);
		assert_eq!(s.mail(NEW), [code], "no notice");
		assert!(s.mail(ANA).is_empty());
	}

	// @BR-004 @FR-008
	pub async fn a_new_code_replaces_the_last_one_up_to_the_limit(s: Site) {
		let (_, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		for _ in 0..3 {
			s.post(&session, "/account/email/resend", &[])
				.await
				.goes("/account/email/code");
		}
		let codes = s.mail(NEW);
		assert_eq!(codes.len(), 3, "3 in 15 minutes");
		if codes[1] != codes[2] {
			s.confirm(&session, &codes[1])
				.await
				.shows(StatusCode::UNPROCESSABLE_ENTITY, "no es válido");
		}
		// Past the limit, the last one sent is still good.
		s.confirm(&session, &codes[2])
			.await
			.goes("/account?done=email");
	}

	/// Would the pending change accept its own code now?
	async fn acceptable(s: &Site, sub: &AccountId) -> bool {
		let mut tx = s.h.unit_of_work.begin().await.unwrap();
		let pending = tx.email_changes().find(sub).await.unwrap();
		let mut pending = pending.expect("a pending change");
		pending.submit(s.h.adapters.clock.now(), true) == SubmitOutcome::Accepted
	}

	// @BR-004 @BR-012: who never got a code cannot prove the address by guessing
	pub async fn a_code_that_was_not_sent_is_never_accepted(s: Site) {
		const OTHER: &str = "ana@otro.co";
		let (sub, session) = s.ana().await;
		for email in [NEW, OTHER] {
			for _ in 0..3 {
				s.ask_email(&session, email).await;
			}
		}
		assert!(acceptable(&s, &sub).await, "the last one was sent");
		// Over the limit, changing between addresses gives no new guesses.
		for email in [NEW, OTHER, NEW] {
			s.ask_email(&session, email)
				.await
				.goes("/account/email/code");
			let page = s.get(&session, "/account/email/code").await;
			page.shows(StatusCode::OK, email);
			assert!(!acceptable(&s, &sub).await, "{email}");
		}
		assert_eq!((s.mail(NEW).len(), s.mail(OTHER).len()), (3, 3));
		// The address of another account.
		s.account(LUIS, AdminRole::NotGranted).await;
		s.ask_email(&session, LUIS).await;
		assert!(!acceptable(&s, &sub).await, "taken");
		// A message that could not be sent.
		s.h.advance(901);
		let session = s.session(&sub);
		s.h.fail_sends.store(true, Ordering::SeqCst);
		s.ask_email(&session, NEW).await;
		let page = s.get(&session, "/account/email/code").await;
		page.shows(StatusCode::OK, NEW);
		assert!(!acceptable(&s, &sub).await, "not sent");
		s.h.fail_sends.store(false, Ordering::SeqCst);
		s.post(&session, "/account/email/resend", &[]).await;
		assert!(acceptable(&s, &sub).await);
	}

	// @BR-004: 5 failures or 10 minutes
	pub async fn a_code_stops_working(s: Site) {
		let (_, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		let code = s.mail(NEW).pop().unwrap();
		for _ in 0..5 {
			s.confirm(&session, wrong(&code)).await;
		}
		let late = s.confirm(&session, &code).await;
		late.shows(StatusCode::UNPROCESSABLE_ENTITY, "no es válido");
		s.ask_email(&session, NEW).await;
		let code = s.mail(NEW).pop().unwrap();
		s.h.advance(601);
		let late = s.confirm(&session, &code).await;
		late.shows(StatusCode::UNPROCESSABLE_ENTITY, "no es válido");
		assert!(s.h.account(ANA).await.is_some());
	}

	// @NFR-008: the address of a change that nobody confirmed is not kept
	pub async fn an_old_email_change_is_purged(s: Site) {
		let (_, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		let purge = s.h.adapters.purge_expired();
		purge.run_once().await.unwrap();
		let page = s.get(&session, "/account/email/code").await;
		page.shows(StatusCode::OK, NEW);
		s.h.advance(2 * DAY);
		purge.run_once().await.unwrap();
		s.get(&session, "/account/email/code")
			.await
			.goes("/account/email");
	}

	// @FR-024
	pub async fn an_email_that_cannot_be_asked_for_is_told(s: Site) {
		let (_, session) = s.ana().await;
		for (typed, problem) in [
			("nada", "Escribe un correo válido."),
			("ANA@yimall.co", "Ya es el correo de tu cuenta."),
		] {
			s.ask_email(&session, typed)
				.await
				.shows(StatusCode::UNPROCESSABLE_ENTITY, problem);
		}
		s.get(&session, "/account/email/code")
			.await
			.goes("/account/email");
	}

	// @FR-081 @BR-032: a code that was not sent does not use the limit
	pub async fn an_email_that_is_not_sent_does_not_count(s: Site) {
		let (sub, session) = s.ana().await;
		s.h.fail_sends.store(true, Ordering::SeqCst);
		for _ in 0..3 {
			s.ask_email(&session, NEW).await;
		}
		s.h.fail_sends.store(false, Ordering::SeqCst);
		s.ask_email(&session, NEW).await;
		assert_eq!(s.mail(NEW).len(), 1);
		assert_eq!(s.audited(&sub).await, ["account_notice_failed"; 3]);
	}

	// @FR-027 @FR-028 @BR-013
	pub async fn the_password_changes_and_the_session_ends(s: Site) {
		let (sub, session) = s.ana().await;
		let page = s
			.post(&session, "/account/password", &[("password", NEW_PASSWORD)])
			.await;
		page.shows(StatusCode::OK, "Cerramos todas tus sesiones");
		assert!(page.cookies[0].starts_with(&format!("{SESSION_COOKIE}=; Max-Age=0")));
		assert!(s.accepts(ANA, NEW_PASSWORD).await);
		assert!(!s.accepts(ANA, PASSWORD).await);
		assert_eq!(s.audited(&sub).await, ["password_changed"]);
		assert_eq!(s.published().await, ["password_changed"]);
	}

	// @FR-029 @FR-082
	pub async fn an_invalid_password_tells_its_rules(s: Site) {
		let (sub, session) = s.ana().await;
		for (typed, rule) in [
			("corta", "debe tener al menos un símbolo"),
			("Password1!", "lista de contraseñas filtradas"),
		] {
			let page = s
				.post(&session, "/account/password", &[("password", typed)])
				.await;
			page.shows(StatusCode::UNPROCESSABLE_ENTITY, rule);
			assert!(!page.text.contains(typed));
		}
		assert!(s.accepts(ANA, PASSWORD).await);
		assert!(s.audited(&sub).await.is_empty());
		assert!(s.published().await.is_empty());
	}

	// @FR-030 @FR-031 @FR-032 @FR-033 @BR-014
	pub async fn a_deletion_is_canceled_once_with_its_link(s: Site) {
		let (sub, session) = s.ana().await;
		let page = s.get(&session, "/account/deletion").await;
		page.shows(StatusCode::OK, "Borrar mi cuenta");
		let page = s.post(&session, "/account/deletion", &[]).await;
		page.shows(StatusCode::OK, "Borraste tu cuenta");
		assert!(page.cookies[0].starts_with(&format!("{SESSION_COOKIE}=;")));
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
		let sent = s.mail(ANA).pop().unwrap();
		let (due_at, link) = sent.split_once(' ').unwrap();
		assert_eq!(due_at, (T0 + 30 * DAY).to_string());
		let link = link.strip_prefix(ISSUER).unwrap();
		let token = link.split_once("?token=").unwrap().1;
		// The account is gone for its pages.
		let gone = s.get(&session, "/account").await;
		gone.goes("/authorize?recent=false&mfa=false");

		s.h.advance(10 * DAY);
		let open = s.send(Method::GET, link, &[], String::new()).await;
		open.shows(StatusCode::OK, "Conservar mi cuenta");
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
		let nobody = Session(String::new());
		let fields = [("token", token)];
		let uri = "/account/deletion/cancel";
		let foreign = s
			.post_with(&nobody, uri, "https://evil.example", &fields)
			.await;
		assert_eq!(foreign.status, StatusCode::FORBIDDEN);
		let done = s.post_with(&nobody, uri, ISSUER, &fields).await;
		done.shows(StatusCode::OK, "Conservas tu cuenta");
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		// Used.
		let again = s.send(Method::GET, link, &[], String::new()).await;
		again.shows(StatusCode::NOT_FOUND, "El enlace no es válido");
		let again = s.post_with(&nobody, uri, ISSUER, &fields).await;
		again.shows(StatusCode::NOT_FOUND, "El enlace no es válido");
		assert_eq!(
			s.audited(&sub).await,
			["account_deletion_requested", "account_deletion_canceled"]
		);
	}

	// @FR-033
	pub async fn an_expired_or_unknown_link_changes_nothing(s: Site) {
		let (_, session) = s.ana().await;
		s.post(&session, "/account/deletion", &[]).await;
		let sent = s.mail(ANA).pop().unwrap();
		let token = sent.split_once("?token=").unwrap().1.to_owned();
		s.h.advance(30 * DAY);
		let nobody = Session(String::new());
		let uri = "/account/deletion/cancel";
		let unknown = "A".repeat(43);
		for token in [token.as_str(), unknown.as_str(), "corto", ""] {
			let link = format!("{uri}?token={token}");
			let page = s.send(Method::GET, &link, &[], String::new()).await;
			page.shows(StatusCode::NOT_FOUND, "El enlace no es válido");
			let page = s.post_with(&nobody, uri, ISSUER, &[("token", token)]).await;
			page.shows(StatusCode::NOT_FOUND, "El enlace no es válido");
		}
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
	}

	// @FR-068
	pub async fn an_administrator_cannot_delete_their_account(s: Site) {
		let sub = s.account(ANA, AdminRole::Granted).await;
		let session = s.session(&sub);
		let page = s.get(&session, "/account/deletion").await;
		page.shows(StatusCode::CONFLICT, "otro administrador");
		let page = s.post(&session, "/account/deletion", &[]).await;
		page.shows(StatusCode::CONFLICT, "otro administrador");
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		assert!(s.mail(ANA).is_empty());
	}

	// @FR-133 @FR-134 @FR-135
	pub async fn the_applications_are_shown_and_retired(s: Site) {
		let (_, session) = s.ana().await;
		s.applications
			.known
			.lock()
			.unwrap()
			.push(ConnectedApplication {
				client_id: "app-fletes".into(),
				name: Some("Fletes <b>".into()),
				since: Timestamp::from_epoch_secs(T0),
				permissions: vec!["acceso a tu correo".into()],
			});
		let page = s.get(&session, "/account").await;
		page.shows(StatusCode::OK, "Fletes &lt;b&gt;");
		page.shows(StatusCode::OK, "acceso a tu correo");
		*s.applications.down.lock().unwrap() = true;
		let page = s.get(&session, "/account").await;
		page.shows(StatusCode::OK, "no podemos consultar tus aplicaciones");
		page.shows(StatusCode::OK, ANA);
		let fields = [("client_id", "app-fletes")];
		let uri = "/account/applications/revoke";
		let page = s.post(&session, uri, &fields).await;
		assert_eq!(page.status, StatusCode::SERVICE_UNAVAILABLE);
		*s.applications.down.lock().unwrap() = false;
		s.post(&session, uri, &fields)
			.await
			.goes("/account?done=access");
		let page = s.get(&session, "/account").await;
		page.shows(StatusCode::OK, "No has dado acceso a ninguna aplicación");
	}

	// US-026 @FR-136 @FR-139 @BR-036
	pub async fn the_api_gives_the_account_of_the_session_without_tokens(s: Site) {
		let nobody = s
			.send(Method::GET, "/accounts/me", &[], String::new())
			.await;
		nobody.fails(StatusCode::UNAUTHORIZED, "unauthenticated");
		let (sub, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		s.applications
			.known
			.lock()
			.unwrap()
			.push(ConnectedApplication {
				client_id: "rutas".into(),
				name: Some("Rutas".into()),
				since: Timestamp::from_epoch_secs(T0),
				permissions: vec!["acceso a tu correo".into()],
			});
		let page = s.get(&session, "/accounts/me").await;
		page.shows(StatusCode::OK, ANA);
		assert!(!page.text.contains(LUIS) && !page.text.contains(&session.0));
		let app = &page.json()["applications"]["items"][0];
		assert_eq!(app["name"], "Rutas");
		assert_eq!(app["permissions"], json!(["acceso a tu correo"]));
		// FR-135
		*s.applications.down.lock().unwrap() = true;
		let account = s.read(&session).await;
		assert!(account["applications"].is_null());
		assert_eq!(account["email"], ANA);

		let mut edit = json!({
			"given_name": "Ana María", "family_name": "Gómez",
			"birth_date": "1990-04-15", "alias": "ana.r", "phone": "",
		});
		let saved = s
			.call(&session, Method::PUT, "/accounts/me/profile", edit.clone())
			.await;
		assert_eq!(saved.status, StatusCode::NO_CONTENT);
		assert_eq!(s.read(&session).await["alias"], "ana.r");
		assert_eq!(s.audited(&sub).await, ["profile_updated"]);
		edit["given_name"] = json!("");
		edit["birth_date"] = json!("2020-01-01");
		let refused = s
			.call(&session, Method::PUT, "/accounts/me/profile", edit)
			.await;
		refused.fails(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request");
		assert_eq!(
			refused.json()["fields"],
			json!([
				{"field": "given_name", "rule": "required"},
				{"field": "birth_date", "rule": "underage"},
			])
		);
		assert_eq!(s.read(&session).await["given_name"], "Ana María");
	}

	// US-026 @FR-137
	pub async fn the_api_refuses_a_change_without_its_csrf_token(s: Site) {
		let (_, session) = s.ana().await;
		let luis = s.account(LUIS, AdminRole::NotGranted).await;
		let token = |account: Value| account["csrf_token"].as_str().unwrap().to_owned();
		let own = token(s.read(&session).await);
		let other = token(s.read(&s.session(&luis)).await);
		for (method, uri) in [
			(Method::PUT, "/accounts/me/profile"),
			(Method::POST, "/accounts/me/email"),
			(Method::POST, "/accounts/me/email/confirm"),
			(Method::POST, "/accounts/me/email/resend"),
			(Method::PUT, "/accounts/me/password"),
			(Method::POST, "/accounts/me/deletion"),
			(Method::DELETE, "/accounts/me/applications/rutas"),
		] {
			for (origin, csrf) in [
				(ISSUER, ""),
				(ISSUER, other.as_str()),
				("https://evil.example", own.as_str()),
			] {
				s.call_with(&session, method.clone(), uri, origin, csrf, json!({}))
					.await
					.fails(StatusCode::FORBIDDEN, "csrf_invalid");
			}
		}
		assert!(s.mail(ANA).is_empty());
	}

	// US-026 @FR-138
	pub async fn the_api_sign_in_only_returns_to_an_account_screen(s: Site) {
		let (_, session) = s.ana().await;
		for (target, kept) in [
			("/account/email", "email"),
			("https://evil.example", "home"),
			("//evil.example", "home"),
			("", "home"),
		] {
			let uri = format!(
				"/accounts/sign-in?{}",
				form_urlencoded::Serializer::new(String::new())
					.append_pair("target", target)
					.finish()
			);
			let page = s.get(&session, &uri).await;
			page.goes("/authorize?recent=false&mfa=false");
			assert!(
				page.cookies[0].contains(&format!(".{kept};")),
				"{target}: {}",
				page.cookies[0]
			);
		}
		s.get(
			&session,
			"/accounts/sign-in?target=/account/password&recent=true",
		)
		.await
		.goes("/authorize?recent=true&mfa=false");
	}

	// US-026 @FR-140 @BR-011
	pub async fn the_api_asks_for_a_recent_authentication(s: Site) {
		let (_, session) = s.ana().await;
		let ready = s.get(&session, "/accounts/me/sensitive").await;
		ready.shows(StatusCode::OK, "deletion_due_at");
		s.h.advance(301);
		s.get(&session, "/accounts/me/sensitive")
			.await
			.fails(StatusCode::UNAUTHORIZED, "insufficient_user_authentication");
		for (method, uri) in [
			(Method::POST, "/accounts/me/email"),
			(Method::PUT, "/accounts/me/password"),
			(Method::POST, "/accounts/me/deletion"),
		] {
			s.call(
				&session,
				method,
				uri,
				json!({"email": NEW, "password": NEW_PASSWORD}),
			)
			.await
			.fails(StatusCode::UNAUTHORIZED, "insufficient_user_authentication");
		}
		assert!(s.accepts(ANA, PASSWORD).await);
	}

	// US-026 @FR-136: correo y contraseña
	pub async fn the_api_changes_the_email_and_the_password(s: Site) {
		let (_, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		let ask = |email: &'static str| {
			s.call(
				&session,
				Method::POST,
				"/accounts/me/email",
				json!({"email": email}),
			)
		};
		ask("nada")
			.await
			.fails(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request");
		// FR-026: un correo ocupado responde lo mismo.
		for email in [LUIS, NEW] {
			assert_eq!(ask(email).await.status, StatusCode::ACCEPTED, "{email}");
		}
		assert_eq!(s.read(&session).await["pending_email"], NEW);
		let code = s.mail(NEW).pop().unwrap();
		let confirm = |code: String| {
			s.call(
				&session,
				Method::POST,
				"/accounts/me/email/confirm",
				json!({"code": code}),
			)
		};
		confirm(wrong(&code).to_owned())
			.await
			.fails(StatusCode::BAD_REQUEST, "invalid_code");
		assert_eq!(confirm(code).await.status, StatusCode::NO_CONTENT);
		assert_eq!(s.read(&session).await["email"], NEW);

		let change = |password: &'static str| {
			s.call(
				&session,
				Method::PUT,
				"/accounts/me/password",
				json!({"password": password}),
			)
		};
		let weak = change("corta").await;
		weak.fails(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request");
		assert!(weak.text.contains("missing_digit"));
		let changed = change(NEW_PASSWORD).await;
		assert_eq!(changed.status, StatusCode::NO_CONTENT);
		assert!(changed.cookies[0].starts_with(&format!("{SESSION_COOKIE}=; Max-Age=0")));
		assert!(s.accepts(NEW, NEW_PASSWORD).await);
	}

	// US-026 @FR-136 @FR-141: borrado y cancelación
	pub async fn the_api_deletes_the_account_and_cancels_without_a_session(s: Site) {
		let (_, session) = s.ana().await;
		let admin = s.account(LUIS, AdminRole::Granted).await;
		s.call(
			&s.session(&admin),
			Method::POST,
			"/accounts/me/deletion",
			json!({}),
		)
		.await
		.fails(StatusCode::CONFLICT, "conflict");
		let deleted = s
			.call(&session, Method::POST, "/accounts/me/deletion", json!({}))
			.await;
		deleted.shows(StatusCode::OK, "due_at");
		let notice = s.mail(ANA).pop().unwrap();
		let token = notice.split("token=").nth(1).unwrap().to_owned();
		let cancel = async |origin: &str, token: &str| {
			s.send(
				Method::POST,
				"/accounts/cancel-deletion",
				&[("origin", origin), ("content-type", "application/json")],
				json!({"token": token}).to_string(),
			)
			.await
		};
		cancel("https://evil.example", &token)
			.await
			.fails(StatusCode::FORBIDDEN, "csrf_invalid");
		cancel(ISSUER, "otro")
			.await
			.fails(StatusCode::BAD_REQUEST, "invalid_link");
		assert_eq!(cancel(ISSUER, &token).await.status, StatusCode::NO_CONTENT);
		assert!(s.accepts(ANA, PASSWORD).await);
		cancel(ISSUER, &token)
			.await
			.fails(StatusCode::BAD_REQUEST, "invalid_link");
	}

	// US-026 @FR-136: retirar un acceso
	pub async fn the_api_retires_an_application(s: Site) {
		let (_, session) = s.ana().await;
		s.applications
			.known
			.lock()
			.unwrap()
			.push(ConnectedApplication {
				client_id: "rutas".into(),
				name: None,
				since: Timestamp::from_epoch_secs(T0),
				permissions: Vec::new(),
			});
		let retire = || {
			s.call(
				&session,
				Method::DELETE,
				"/accounts/me/applications/rutas",
				json!({}),
			)
		};
		assert_eq!(retire().await.status, StatusCode::NO_CONTENT);
		assert_eq!(s.read(&session).await["applications"]["items"], json!([]));
		*s.applications.down.lock().unwrap() = true;
		retire()
			.await
			.fails(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable");
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					let h = Harness::from_adapters(backend.adapters(), backend.uow());
					flows::$name(Site::new(h)).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					let h = Harness::from_adapters(backend.adapters(), backend.uow());
					flows::$name(Site::new(h)).await;
				}
			)+
		}
	};
}

flow_tests!(
	without_a_session_the_browser_signs_in,
	a_person_sees_and_edits_only_their_data,
	an_invalid_or_taken_value_changes_nothing,
	a_form_of_another_site_or_session_is_refused,
	a_sensitive_operation_needs_a_recent_authentication,
	a_sensitive_operation_needs_the_second_factor_of_the_account,
	the_email_changes_once_its_code_is_confirmed,
	an_email_of_another_account_looks_the_same,
	an_email_taken_before_the_confirmation_is_refused,
	a_new_code_replaces_the_last_one_up_to_the_limit,
	a_code_that_was_not_sent_is_never_accepted,
	a_code_stops_working,
	an_old_email_change_is_purged,
	an_email_that_cannot_be_asked_for_is_told,
	an_email_that_is_not_sent_does_not_count,
	the_password_changes_and_the_session_ends,
	an_invalid_password_tells_its_rules,
	a_deletion_is_canceled_once_with_its_link,
	an_expired_or_unknown_link_changes_nothing,
	an_administrator_cannot_delete_their_account,
	the_applications_are_shown_and_retired,
	the_api_gives_the_account_of_the_session_without_tokens,
	the_api_refuses_a_change_without_its_csrf_token,
	the_api_sign_in_only_returns_to_an_account_screen,
	the_api_asks_for_a_recent_authentication,
	the_api_changes_the_email_and_the_password,
	the_api_deletes_the_account_and_cancels_without_a_session,
	the_api_retires_an_application,
);

// Two writers of one account never run at once, although its e-mail (the lock)
// changes while one of them waits. The memory storage runs one at a time.
#[tokio::test(flavor = "multi_thread")]
async fn a_writer_that_waited_for_an_old_email_does_not_write() {
	let Some(backend) = PgBackend::connect_or_skip("stale lock").await else {
		return;
	};
	let h = Harness::from_adapters(backend.adapters(), backend.uow());
	let site = Site::new(h);
	let (sub, session) = site.ana().await;
	let csrf = site.get(&session, "/account").await.hidden("csrf_token");

	let mut tx = site.h.unit_of_work.begin().await.unwrap();
	tx.accounts()
		.lock_email(&Email::parse(ANA).unwrap())
		.await
		.unwrap();
	let mut account = tx.accounts().find_by_id(&sub).await.unwrap().unwrap();
	account
		.change_email(Email::parse(NEW).unwrap(), site.h.adapters.clock.now())
		.unwrap();
	account.pull_events();
	tx.accounts().save(&account).await.unwrap();
	let fields = [
		("csrf_token", csrf.as_str()),
		("given_name", "Otra"),
		("family_name", "Gómez"),
		("birth_date", "1990-01-01"),
	];
	let (page, ()) = tokio::join!(
		site.post_with(&session, "/account/profile", ISSUER, &fields),
		async {
			tokio::time::sleep(std::time::Duration::from_millis(500)).await;
			tx.commit().await.unwrap();
		}
	);
	assert_eq!(
		page.status,
		StatusCode::SERVICE_UNAVAILABLE,
		"{}",
		page.text
	);
	let account = site.h.account(NEW).await.unwrap();
	assert_eq!(account.profile().given_name().as_str(), "Ana");
}
