//! «Mi cuenta» (US-006 to US-009, US-026): its API over the real use cases. The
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

const PROFILE: &str = "/accounts/me/profile";
const EMAIL: &str = "/accounts/me/email";
const CONFIRM: &str = "/accounts/me/email/confirm";
const RESEND: &str = "/accounts/me/email/resend";
const PASSWORD_PATH: &str = "/accounts/me/password";
const DELETION: &str = "/accounts/me/deletion";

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

	/// Did the change go through, with nothing else to tell?
	#[track_caller]
	fn done(&self) {
		assert_eq!(self.status, StatusCode::NO_CONTENT, "{}", self.text);
	}

	/// Rejected values, by field and rule.
	#[track_caller]
	fn rejects(&self, fields: &[(&str, &str)]) {
		self.fails(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request");
		let fields: Vec<Value> = fields
			.iter()
			.map(|(field, rule)| json!({"field": field, "rule": rule}))
			.collect();
		assert_eq!(self.json()["fields"], json!(fields));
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
		self.call(session, Method::POST, EMAIL, json!({"email": email}))
			.await
	}

	async fn confirm(&self, session: &Session, code: &str) -> Page {
		self.call(session, Method::POST, CONFIRM, json!({"code": code}))
			.await
	}

	async fn resend(&self, session: &Session) -> Page {
		self.call(session, Method::POST, RESEND, json!({})).await
	}

	async fn save(&self, session: &Session, profile: &Value) -> Page {
		self.call(session, Method::PUT, PROFILE, profile.clone())
			.await
	}

	async fn set_password(&self, session: &Session, password: &str) -> Page {
		let body = json!({"password": password});
		self.call(session, Method::PUT, PASSWORD_PATH, body).await
	}

	async fn delete(&self, session: &Session) -> Page {
		self.call(session, Method::POST, DELETION, json!({})).await
	}

	/// Without a session: the link of the message is the credential.
	async fn cancel(&self, origin: &str, token: &str) -> Page {
		self.send(
			Method::POST,
			"/accounts/cancel-deletion",
			&[("origin", origin), ("content-type", "application/json")],
			json!({"token": token}).to_string(),
		)
		.await
	}

	/// The address that waits for its code.
	async fn pending(&self, session: &Session) -> Value {
		self.read(session).await["pending_email"].clone()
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

	const BAD: StatusCode = StatusCode::BAD_REQUEST;
	const CODE: &str = "invalid_code";

	// @FR-020 @FR-132 @FR-131 @FR-139
	pub async fn without_a_session_nothing_is_shown(s: Site) {
		let started = s
			.send(Method::GET, "/accounts/sign-in", &[], String::new())
			.await;
		started.goes("/authorize?recent=false&mfa=false");
		assert!(started.cookies[0].contains("HttpOnly; Secure; SameSite=Lax"));
		let nobody = Session("nobody".into());
		s.save(&nobody, &json!({}))
			.await
			.fails(StatusCode::UNAUTHORIZED, "unauthenticated");
		let (_, session) = s.ana().await;
		*s.sign_in.down.lock().unwrap() = true;
		let page = s.get(&session, "/accounts/me").await;
		page.fails(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable");
		assert!(!page.text.contains(ANA));
	}

	// @FR-144: with or without a session, «Mi cuenta» decides what follows
	pub async fn the_root_leads_to_the_account(s: Site) {
		let stranger = s.send(Method::GET, "/", &[], String::new()).await;
		stranger.goes("/account");
		assert!(stranger.cookies.is_empty(), "{:?}", stranger.cookies);
		// Nothing of the query goes along: it is not an open redirect.
		let uri = "/?target=https://otro.example";
		s.send(Method::GET, uri, &[], String::new())
			.await
			.goes("/account");
		let (_, session) = s.ana().await;
		s.get(&session, "/").await.goes("/account");
	}

	// @FR-131 @NFR-011: the interface tells it, and nothing repeats by itself
	pub async fn a_sign_in_that_does_not_finish_ends_in_its_screen(s: Site) {
		const FAILED: &str = "/account/sign-in-failed";
		let callback = "/account/callback?code=c&state=x";
		let strange = s.send(Method::GET, callback, &[], String::new()).await;
		strange.goes(FAILED);
		let started = s
			.send(Method::GET, "/accounts/sign-in", &[], String::new())
			.await;
		let cookie = started.cookies[0].split(';').next().unwrap();
		let headers = [("cookie", cookie)];
		let page = s.send(Method::GET, callback, &headers, String::new()).await;
		page.goes(FAILED);
		assert!(page.cookies[0].contains("Max-Age=0"), "{:?}", page.cookies);
	}

	// @FR-021 @FR-022 @BR-002 @BR-016
	pub async fn a_person_sees_and_edits_only_their_data(s: Site) {
		let (sub, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		let page = s.get(&session, "/accounts/me").await;
		page.shows(StatusCode::OK, ANA);
		assert!(!page.text.contains(LUIS));

		let mut edit = json!({
			"given_name": "Ana María", "family_name": "Gómez",
			"birth_date": "1990-04-15", "alias": "ana.gomez",
			"phone": "+573001234567",
		});
		s.save(&session, &edit).await.done();
		let shown = s.read(&session).await;
		for (field, value) in edit.as_object().unwrap() {
			assert_eq!(&shown[field], value, "{field}");
		}
		// Saved again without a change: nothing to record.
		s.save(&session, &edit).await.done();
		assert_eq!(s.audited(&sub).await, ["profile_updated"]);
		assert!(s.published().await.is_empty(), "local only");

		edit["phone"] = json!("");
		s.save(&session, &edit).await.done();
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
		for (given, birth, alias, problem) in [
			("", "1990-01-01", "", ("given_name", "required")),
			("Eva", "2020-01-01", "", ("birth_date", "underage")),
			("Eva", "1990-01-01", "luis.r", ("alias", "taken")),
		] {
			let edit = json!({
				"given_name": given, "family_name": "Gómez",
				"birth_date": birth, "alias": alias, "phone": "",
			});
			s.save(&session, &edit).await.rejects(&[problem]);
		}
		assert!(s.audited(&sub).await.is_empty());
	}

	// @BR-011: with a factor, the password alone is not enough
	pub async fn a_sensitive_operation_needs_the_second_factor_of_the_account(s: Site) {
		const SENSITIVE: &str = "/accounts/me/sensitive";
		let (sub, session) = s.ana().await;
		let factor = s.h.adapters.store_email_factor();
		factor.execute(&sub).await.unwrap();
		s.get(&session, SENSITIVE)
			.await
			.fails(StatusCode::UNAUTHORIZED, "insufficient_user_authentication");
		s.get(
			&session,
			"/accounts/sign-in?target=/account/password&recent=true",
		)
		.await
		.goes("/authorize?recent=true&mfa=true");
		let strong = Session(session.0.replace("~pwd", "~mfa"));
		let page = s.get(&strong, SENSITIVE).await;
		assert_eq!(page.status, StatusCode::OK);
	}

	// @FR-024 @FR-025 @FR-086 @BR-012
	pub async fn the_email_changes_once_its_code_is_confirmed(s: Site) {
		let (sub, session) = s.ana().await;
		let asked = s.ask_email(&session, NEW).await;
		assert_eq!(asked.status, StatusCode::ACCEPTED, "{}", asked.text);
		assert_eq!(s.pending(&session).await, NEW);
		assert!(s.h.account(NEW).await.is_none());
		let code = s.mail(NEW).pop().unwrap();
		s.confirm(&session, wrong(&code)).await.fails(BAD, CODE);
		s.confirm(&session, &code).await.done();
		let account = s.h.account(NEW).await.unwrap();
		assert_eq!(account.id(), &sub);
		assert!(account.email_verified());
		assert!(s.h.account(ANA).await.is_none());
		assert_eq!(s.mail(ANA), ["changed"]);
		assert_eq!(s.audited(&sub).await, ["email_changed"]);
		assert_eq!(s.published().await, ["email_changed"]);
		// The code is used once.
		s.confirm(&session, &code).await.fails(BAD, CODE);
		assert!(s.pending(&session).await.is_null());
	}

	// @FR-026 @BR-006
	pub async fn an_email_of_another_account_looks_the_same(s: Site) {
		let (sub, session) = s.ana().await;
		s.account(LUIS, AdminRole::NotGranted).await;
		let taken = s.ask_email(&session, LUIS).await;
		assert_eq!(s.pending(&session).await, LUIS);
		assert_eq!(s.mail(LUIS), ["taken"]);
		for code in ["000000", "999999"] {
			s.confirm(&session, code).await.fails(BAD, CODE);
		}
		let free = s.ask_email(&session, NEW).await;
		assert_eq!((taken.status, taken.text), (free.status, free.text));
		assert_eq!(s.h.account(ANA).await.unwrap().id(), &sub);
		assert!(s.audited(&sub).await.is_empty());
	}

	// @FR-101
	pub async fn an_email_taken_before_the_confirmation_is_refused(s: Site) {
		let (sub, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		let code = s.mail(NEW).pop().unwrap();
		s.account(NEW, AdminRole::NotGranted).await;
		let refused = s.confirm(&session, &code).await;
		refused.fails(StatusCode::CONFLICT, "conflict");
		refused.shows(
			StatusCode::CONFLICT,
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
			let resent = s.resend(&session).await;
			assert_eq!(resent.status, StatusCode::ACCEPTED, "{}", resent.text);
		}
		let codes = s.mail(NEW);
		assert_eq!(codes.len(), 3, "3 in 15 minutes");
		if codes[1] != codes[2] {
			s.confirm(&session, &codes[1]).await.fails(BAD, CODE);
		}
		// Past the limit, the last one sent is still good.
		s.confirm(&session, &codes[2]).await.done();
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
			let asked = s.ask_email(&session, email).await;
			assert_eq!(asked.status, StatusCode::ACCEPTED, "{}", asked.text);
			assert_eq!(s.pending(&session).await, email);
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
		assert_eq!(s.pending(&session).await, NEW);
		assert!(!acceptable(&s, &sub).await, "not sent");
		s.h.fail_sends.store(false, Ordering::SeqCst);
		s.resend(&session).await;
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
		s.confirm(&session, &code).await.fails(BAD, CODE);
		s.ask_email(&session, NEW).await;
		let code = s.mail(NEW).pop().unwrap();
		s.h.advance(601);
		s.confirm(&session, &code).await.fails(BAD, CODE);
		assert!(s.h.account(ANA).await.is_some());
	}

	// @NFR-008: the address of a change that nobody confirmed is not kept
	pub async fn an_old_email_change_is_purged(s: Site) {
		let (_, session) = s.ana().await;
		s.ask_email(&session, NEW).await;
		let purge = s.h.adapters.purge_expired();
		purge.run_once().await.unwrap();
		assert_eq!(s.pending(&session).await, NEW);
		s.h.advance(2 * DAY);
		purge.run_once().await.unwrap();
		assert!(s.pending(&session).await.is_null());
	}

	// @FR-024
	pub async fn an_email_that_cannot_be_asked_for_is_told(s: Site) {
		let (_, session) = s.ana().await;
		for (typed, rule) in [("nada", "invalid_format"), ("ANA@yimall.co", "current")] {
			s.ask_email(&session, typed)
				.await
				.rejects(&[("email", rule)]);
		}
		assert!(s.pending(&session).await.is_null());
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
		let page = s.set_password(&session, NEW_PASSWORD).await;
		page.done();
		assert!(page.cookies[0].starts_with(&format!("{SESSION_COOKIE}=; Max-Age=0")));
		assert!(s.accepts(ANA, NEW_PASSWORD).await);
		assert!(!s.accepts(ANA, PASSWORD).await);
		assert_eq!(s.audited(&sub).await, ["password_changed"]);
		assert_eq!(s.published().await, ["password_changed"]);
	}

	// @FR-029 @FR-082
	pub async fn an_invalid_password_tells_its_rules(s: Site) {
		let (sub, session) = s.ana().await;
		for (typed, rule) in [("corta", "missing_symbol"), ("Password1!", "leaked")] {
			let page = s.set_password(&session, typed).await;
			page.fails(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request");
			page.shows(StatusCode::UNPROCESSABLE_ENTITY, rule);
			assert!(!page.text.contains(typed));
		}
		assert!(s.accepts(ANA, PASSWORD).await);
		assert!(s.audited(&sub).await.is_empty());
		assert!(s.published().await.is_empty());
	}

	// @FR-030 @FR-031 @FR-032 @FR-033 @BR-014 @FR-141
	pub async fn a_deletion_is_canceled_once_with_its_link(s: Site) {
		let (sub, session) = s.ana().await;
		let page = s.delete(&session).await;
		page.shows(StatusCode::OK, "due_at");
		assert!(page.cookies[0].starts_with(&format!("{SESSION_COOKIE}=;")));
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
		let sent = s.mail(ANA).pop().unwrap();
		let (due_at, link) = sent.split_once(' ').unwrap();
		assert_eq!(due_at, (T0 + 30 * DAY).to_string());
		// The screen of `identity-web` that asks to confirm it.
		let (screen, token) = link.split_once("?token=").unwrap();
		assert_eq!(screen, format!("{ISSUER}/account/deletion/cancel"));
		// The account is gone for its session.
		s.get(&session, "/accounts/me")
			.await
			.fails(StatusCode::UNAUTHORIZED, "unauthenticated");

		s.h.advance(10 * DAY);
		s.cancel("https://evil.example", token)
			.await
			.fails(StatusCode::FORBIDDEN, "csrf_invalid");
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
		s.cancel(ISSUER, token).await.done();
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		// Used.
		s.cancel(ISSUER, token).await.fails(BAD, "invalid_link");
		assert_eq!(
			s.audited(&sub).await,
			["account_deletion_requested", "account_deletion_canceled"]
		);
	}

	// @FR-033
	pub async fn an_expired_or_unknown_link_changes_nothing(s: Site) {
		let (_, session) = s.ana().await;
		s.delete(&session).await;
		let sent = s.mail(ANA).pop().unwrap();
		let token = sent.split_once("?token=").unwrap().1.to_owned();
		s.h.advance(30 * DAY);
		let unknown = "A".repeat(43);
		for token in [token.as_str(), unknown.as_str(), "corto", ""] {
			s.cancel(ISSUER, token).await.fails(BAD, "invalid_link");
		}
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::PendingDeletion);
	}

	// @FR-068
	pub async fn an_administrator_cannot_delete_their_account(s: Site) {
		let sub = s.account(ANA, AdminRole::Granted).await;
		let session = s.session(&sub);
		assert_eq!(s.read(&session).await["is_administrator"], true);
		s.delete(&session)
			.await
			.fails(StatusCode::CONFLICT, "conflict");
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		assert!(s.mail(ANA).is_empty());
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
				("null", own.as_str()),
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

	// US-026 @FR-023 @FR-140 @BR-011
	pub async fn the_api_asks_for_a_recent_authentication(s: Site) {
		let (_, session) = s.ana().await;
		s.h.advance(300);
		let ready = s.get(&session, "/accounts/me/sensitive").await;
		ready.shows(StatusCode::OK, "deletion_due_at");
		s.h.advance(1);
		s.get(&session, "/accounts/me/sensitive")
			.await
			.fails(StatusCode::UNAUTHORIZED, "insufficient_user_authentication");
		for (method, uri) in [
			(Method::POST, EMAIL),
			(Method::PUT, PASSWORD_PATH),
			(Method::POST, DELETION),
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
		assert!(s.mail(NEW).is_empty());
		assert!(s.accepts(ANA, PASSWORD).await);
		let account = s.h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		// The data that are not sensitive are still shown.
		assert_eq!(s.read(&session).await["email"], ANA);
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
	without_a_session_nothing_is_shown,
	the_root_leads_to_the_account,
	a_sign_in_that_does_not_finish_ends_in_its_screen,
	a_person_sees_and_edits_only_their_data,
	an_invalid_or_taken_value_changes_nothing,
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
	the_api_gives_the_account_of_the_session_without_tokens,
	the_api_refuses_a_change_without_its_csrf_token,
	the_api_sign_in_only_returns_to_an_account_screen,
	the_api_asks_for_a_recent_authentication,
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
	let csrf = site.read(&session).await["csrf_token"]
		.as_str()
		.unwrap()
		.to_owned();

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
	let edit = json!({
		"given_name": "Otra", "family_name": "Gómez", "birth_date": "1990-01-01",
	});
	let (page, ()) = tokio::join!(
		site.call_with(&session, Method::PUT, PROFILE, ISSUER, &csrf, edit),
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
