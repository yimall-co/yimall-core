//! «Mi cuenta» in the composed app (US-006 to US-009 of
//! `identity-and-accounts`): its real OpenID Connect flow, the end of its
//! session, a password change that closes every session, and the applications.

use identity_provider::identity_and_accounts::application::ports::EmailContent as AccountEmail;
use identity_provider::identity_and_accounts::interface::http::pages::{
	LOGIN_COOKIE, SESSION_COOKIE,
};

use super::*;

const NEW_PASSWORD: &str = "Ruta#Nueva26";
/// The screen of a sign-in that did not finish (FR-075 of `identity-web`).
const FAILED: &str = "/account/sign-in-failed";

impl Browser<'_> {
	/// Navigates as `identity-web` does, until a screen that needs the person.
	async fn follow(&mut self, uri: &str) -> String {
		let mut uri = uri.to_owned();
		for _ in 0..10 {
			if let Some(id) = uri.strip_prefix("/signin/requests/") {
				let step = self.resolve(id).await;
				if step.json()["action"] != "return_to_authorization" {
					return uri;
				}
				uri = step.next();
			} else if uri.starts_with("/account") && !is_engine(&uri) {
				return uri;
			} else {
				let reply = self.get(&uri).await;
				assert_eq!(reply.status, StatusCode::SEE_OTHER, "{uri}: {}", reply.text);
				let next = reply.location();
				uri = next.strip_prefix(ISSUER).unwrap_or(next).to_owned();
			}
		}
		panic!("too many redirects: {uri}");
	}

	/// Opens a screen of the account, signing in when it is asked for.
	async fn open_as(&mut self, target: &str, email: &str, password: &str) -> Reply {
		let mut at = self
			.follow(&format!("/accounts/sign-in?target={target}"))
			.await;
		if let Some(id) = at.strip_prefix("/signin/requests/") {
			let back = self.password(id, email, password).await.next();
			at = self.follow(&back).await;
		}
		assert_eq!(at, target);
		let account = self.get("/accounts/me").await;
		assert_eq!(account.status, StatusCode::OK, "{}", account.text);
		account
	}

	async fn open(&mut self, target: &str) -> Reply {
		self.open_as(target, EMAIL, PASSWORD).await
	}

	/// A change of the account that was shown.
	async fn submit(&mut self, account: &Reply, method: Method, uri: &str, body: Value) -> Reply {
		let account = account.json();
		let csrf = account["csrf_token"].as_str().unwrap();
		self.change(method, uri, csrf, &body).await
	}

	/// Is the browser asked for its credentials to see its account?
	async fn must_sign_in(&mut self) -> bool {
		if self.get("/accounts/me").await.status == StatusCode::OK {
			return false;
		}
		self.follow("/accounts/sign-in?target=/account")
			.await
			.starts_with("/signin/requests/")
	}
}

/// What the gateway sends to the engine under `/account`.
fn is_engine(uri: &str) -> bool {
	uri.starts_with("/accounts/") || uri.starts_with("/account/callback")
}

impl App {
	async fn deliver(&self) {
		let relay = self.identity.outbox_relay();
		while relay.poll_once().await.expect("relay").progress() {}
		self.relay().await;
	}
}

// FR-020, FR-021, FR-131, FR-132
async fn session(app: &App) {
	let mut browser = Browser::new(&app.router);
	let started = browser.get("/accounts/sign-in?target=/account").await;
	assert_eq!(started.param("client_id").as_deref(), Some(&*app.pages.id));
	assert_eq!(
		started.param("code_challenge_method").as_deref(),
		Some("S256")
	);
	assert_eq!(started.param("max_age"), None);
	let page = browser.open("/account").await;
	assert_eq!(page.json()["email"], EMAIL);
	assert_eq!(page.headers[header::CACHE_CONTROL], "no-store");
	assert!(!browser.cookies.contains_key(LOGIN_COOKIE));
	let token = browser.cookies[SESSION_COOKIE].clone();
	assert!(!page.text.contains(&token));

	// The cookie is gone and the session of Yimall is not: no credentials.
	browser.cookies.remove(SESSION_COOKIE);
	let missing = browser.get("/accounts/me").await;
	assert_eq!(missing.status, StatusCode::UNAUTHORIZED);
	let at = browser.follow("/accounts/sign-in?target=/account").await;
	assert_eq!(at, "/account");
	assert_eq!(browser.get("/accounts/me").await.json()["email"], EMAIL);

	// The token of another client is not a session, although it is first party.
	let mut other = Browser::new(&app.router);
	let code = other.sign_in(&app.web.id).await;
	let tokens = app.exchange(&code).await.json();
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let id_token = tokens["id_token"].as_str().unwrap().to_owned();
	let mut stranger = Browser::new(&app.router);
	stranger.cookies.insert(SESSION_COOKIE.to_owned(), access);
	assert!(stranger.must_sign_in().await);

	// Signing out of Yimall ends the session of the pages (single sign-on).
	let page = other.open("/account").await;
	assert!(page.text.contains(EMAIL), "{}", page.text);
	other.log_out(&app.web.id, &id_token).await;
	assert!(other.must_sign_in().await);
	// The other browser keeps its own.
	assert!(!browser.must_sign_in().await);
}

// NFR-011: the answer of another attempt, or without one, opens nothing
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_ends_only_in_the_browser_that_started_it() {
	let app = compose(None, true).await;
	let mut ana = Browser::new(&app.router);
	let at = ana.follow("/accounts/sign-in?target=/account").await;
	let id = at.strip_prefix("/signin/requests/").unwrap();
	ana.sign_in_as(EMAIL, id).await;
	let answer = ana.get(&format!("/authorize/resume/{id}")).await;
	let callback = answer.location().strip_prefix(ISSUER).unwrap().to_owned();

	let mut victim = Browser::new(&app.router);
	let refused = victim.get(&callback).await;
	assert_eq!(refused.location(), FAILED, "{}", refused.text);
	victim.get("/accounts/sign-in?target=/account").await;
	let refused = victim.get(&callback).await;
	assert_eq!(refused.location(), FAILED, "{}", refused.text);
	assert!(!victim.cookies.contains_key(SESSION_COOKIE));

	let done = ana.get(&callback).await;
	assert_eq!(done.location(), "/account", "{}", done.text);
	// A code is used once.
	let again = ana.get(&callback).await;
	assert_eq!(again.location(), FAILED, "{}", again.text);
}

// FR-023, FR-027, FR-028 and FR-101, FR-075 of `authentication`
async fn password(app: &App) {
	let (mut first, mut second) = (Browser::new(&app.router), Browser::new(&app.router));
	first.open("/account").await;
	second.open("/account").await;

	// Too old: `authorization` is asked for a new authentication.
	app.identity_clock.set(now());
	app.identity_clock.advance_secs(400);
	let stale = first.get("/accounts/me/sensitive").await;
	assert_eq!(stale.json()["error"], "insufficient_user_authentication");
	let old = first
		.get("/accounts/sign-in?target=/account/password&recent=true")
		.await;
	assert_eq!(old.param("max_age").as_deref(), Some("300"));
	app.identity_clock.advance_secs(-400);

	let page = first.open("/account/password").await;
	app.identity_clock.set(now());
	let body = json!({"password": NEW_PASSWORD});
	let done = first
		.submit(&page, Method::PUT, "/accounts/me/password", body)
		.await;
	assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);
	app.deliver().await;
	for browser in [&mut first, &mut second] {
		assert!(browser.must_sign_in().await);
	}
	let told = app
		.mail
		.sent()
		.iter()
		.filter(|message| matches!(message.content, EmailContent::SecurityNotice(_)))
		.filter(|message| message.recipient.as_str() == EMAIL)
		.count();
	assert!(told >= 1, "the person is told");
	// Instants are whole seconds: a password checked in the very second of the
	// change is taken for the old one. Nobody signs in that fast by hand.
	tokio::time::sleep(std::time::Duration::from_millis(1_100)).await;
	let page = first.open_as("/account", EMAIL, NEW_PASSWORD).await;
	assert!(page.text.contains(EMAIL), "{}", page.text);
}

// FR-030, FR-032 and FR-131: the account that is going away has no session
async fn deletion(app: &App) {
	let mut browser = Browser::new(&app.router);
	app.identity_clock.set(now());
	let page = browser.open("/account/deletion").await;
	let kept = browser.cookies[SESSION_COOKIE].clone();
	let done = browser
		.submit(&page, Method::POST, "/accounts/me/deletion", json!({}))
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.text);
	browser.cookies.insert(SESSION_COOKIE.to_owned(), kept);
	let gone = browser.get("/accounts/me").await;
	assert_eq!(gone.status, StatusCode::UNAUTHORIZED, "{}", gone.text);
	app.deliver().await;
	assert!(browser.must_sign_in().await);

	let link = app
		.account_mail
		.sent()
		.into_iter()
		.find_map(|message| match message.content {
			AccountEmail::OwnDeletionNotice { link, .. } => Some(link.expose().to_owned()),
			_ => None,
		})
		.expect("the link");
	let (screen, token) = link.split_once("?token=").unwrap();
	assert_eq!(screen, format!("{ISSUER}/account/deletion/cancel"));
	let uri = "/accounts/cancel-deletion";
	let done = browser
		.change(Method::POST, uri, "", &json!({"token": token}))
		.await;
	assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);
	let page = browser.open("/account").await;
	assert!(page.text.contains(EMAIL), "{}", page.text);
}

// FR-133, FR-134 and FR-057 of `consent-and-grants`
async fn applications(app: &App) {
	let shop = consent::third_party(app).await;
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&shop.id, &consent::ASKED).await;
	browser.log_in(&id).await;
	let answer = browser.answer(&id, "accept").await;
	let code = answer.param("code").expect("a code");
	let tokens = app.exchange_for(&shop, &code).await;
	let access = tokens["access_token"].as_str().unwrap().to_owned();

	// The third party does not see nor retire what the user granted.
	let own = format!("/consent/grants/{}", shop.id);
	for (method, uri) in [
		(Method::GET, "/consent/grants"),
		(Method::DELETE, own.as_str()),
	] {
		let refused = app.as_user(method, uri, &access).await;
		assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
	}
	assert!(app.is_active(&access).await);

	let page = browser.open("/account").await;
	let shown = &page.json()["applications"]["items"][0];
	assert_eq!(shown["name"], "Tienda <externa>");
	assert!(page.text.contains("acceso a tu correo electrónico"));
	let uri = format!("/accounts/me/applications/{}", shop.id);
	let done = browser.submit(&page, Method::DELETE, &uri, json!({})).await;
	assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);
	app.relay_consent().await;
	assert!(!app.is_active(&access).await);
	let page = browser.get("/accounts/me").await;
	assert!(!page.text.contains("Tienda"), "{}", page.text);
}

fn now() -> Timestamp {
	let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
	Timestamp::from_epoch_secs(since.unwrap().as_secs() as i64)
}

macro_rules! in_both {
	($($flow:ident: $memory:ident, $postgres:ident;)+) => {
		$(
			#[tokio::test(flavor = "multi_thread")]
			async fn $memory() {
				$flow(&compose(None, true).await).await;
			}

			#[tokio::test(flavor = "multi_thread")]
			async fn $postgres() {
				on_own_database(stringify!($flow), |url| async move {
					$flow(&compose(Some(url), true).await).await;
				})
				.await;
			}
		)+
	};
}

in_both!(
	session: the_session_follows_the_one_of_yimall_in_memory,
		the_session_follows_the_one_of_yimall_on_postgresql;
	password: a_password_change_closes_every_session_in_memory,
		a_password_change_closes_every_session_on_postgresql;
	deletion: a_deleted_account_loses_its_session_in_memory,
		a_deleted_account_loses_its_session_on_postgresql;
	applications: the_applications_of_the_user_are_retired_in_memory,
		the_applications_of_the_user_are_retired_on_postgresql;
);

// Without its client the account does not exist.
#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_there_is_no_account() {
	let app = compose(None, false).await;
	let reply = send(&app.router, Method::GET, "/accounts/me", &[], String::new()).await;
	assert_eq!(reply.status, StatusCode::NOT_FOUND);
}
