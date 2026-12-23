//! Reassociation of the sessions a browser presents when the service assigns
//! it a new browser identifier (US-006: FR-110, BR-007): through every route
//! that assigns one and through the use cases. The real use cases over memory
//! and, with `TEST_DATABASE_URL`, over PostgreSQL.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FlowHarness, IP, LUIS, LUIS_PASSWORD};
use http_body_util::BodyExt;
use identity_provider::authentication::application::LoginError;
use identity_provider::authentication::application::session_issue::{
	IssueSession, Issued, Presented, issue_session,
};
use identity_provider::authentication::domain::{
	Acr, BrowserId, RequestContext, Session, SessionCookie, SessionId, SourceIp,
};
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const ORIGIN: &str = "https://idp.yimall.co";
const PEER: &str = "203.0.113.5:44321";
const BROWSER: &str = "__Host-idp_browser";
const SESSION: &str = "__Host-idp_session_";
const MIN: i64 = 60;

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					super::$name(FlowHarness::new(backend.stores())).await;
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
					super::$name(FlowHarness::new(backend.stores())).await;
				}
			)+
		}
	};
}

flow_tests!(
	the_csrf_route_moves_the_presented_sessions_to_the_browser_it_assigns,
	a_failed_login_that_assigns_a_browser_still_moves_the_presented_sessions,
	a_login_that_assigns_a_browser_opens_the_session_beside_the_moved_ones,
	the_recovery_routes_that_assign_a_browser_move_the_presented_sessions,
	a_request_that_keeps_its_browser_cookie_moves_nothing,
	only_valid_sessions_proven_by_their_own_slot_cookie_move,
	sessions_left_under_several_identifiers_move_together_and_count_to_the_limit,
	of_two_sessions_of_one_account_only_the_newest_authentication_moves,
	the_move_and_the_new_session_share_one_transaction,
	two_browsers_moving_the_same_sessions_at_once_do_not_deadlock,
);

// --- a browser over HTTP ---

struct Api {
	h: FlowHarness,
	router: Router,
}

#[derive(Clone, Default)]
struct Client {
	jar: BTreeMap<String, String>,
	token: String,
}

impl Client {
	/// The browser loses its persistent browser cookie and keeps the rest.
	fn lose_browser_cookie(&mut self) {
		self.jar.remove(BROWSER).expect("it had a browser cookie");
	}

	fn browser(&self) -> BrowserId {
		BrowserId::parse(&self.jar[BROWSER]).expect("browser id")
	}

	fn session_cookie(&self, slot: u8) -> SessionCookie {
		SessionCookie::parse(&self.jar[&format!("{SESSION}{slot}")]).expect("session cookie")
	}

	fn only_slot(&self, slot: u8) -> String {
		format!("{SESSION}{slot}={}", self.jar[&format!("{SESSION}{slot}")])
	}
}

impl Api {
	fn new(h: FlowHarness) -> Self {
		let state = AuthnHttpState::new(
			h.flow.clone(),
			h.second_factor.clone(),
			AllowedOrigin::from_issuer(ORIGIN).unwrap(),
		)
		.with_recovery(h.recovery.clone());
		Self {
			router: build_router(state),
			h,
		}
	}

	/// Sends the request with the cookies of the client and stores the ones of
	/// the answer.
	async fn send(
		&self,
		client: &mut Client,
		path: &str,
		body: Option<Value>,
	) -> (StatusCode, Value) {
		let cookies: Vec<String> = client
			.jar
			.iter()
			.map(|(name, value)| format!("{name}={value}"))
			.collect();
		let mut request = Request::builder().uri(path);
		if !cookies.is_empty() {
			request = request.header(header::COOKIE, cookies.join("; "));
		}
		let mut request = match body {
			Some(body) => request
				.method("POST")
				.header(header::ORIGIN, ORIGIN)
				.header("x-csrf-token", &client.token)
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(body.to_string())),
			None => request.body(Body::empty()),
		}
		.unwrap();
		let peer: SocketAddr = PEER.parse().unwrap();
		request.extensions_mut().insert(ConnectInfo(peer));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let status = response.status();
		for line in response.headers().get_all(header::SET_COOKIE) {
			let pair = line.to_str().unwrap().split(';').next().unwrap();
			let (name, value) = pair.split_once('=').unwrap();
			if value.is_empty() {
				client.jar.remove(name);
			} else {
				client.jar.insert(name.to_owned(), value.to_owned());
			}
		}
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		(
			status,
			serde_json::from_slice(&bytes).unwrap_or(Value::Null),
		)
	}

	async fn csrf(&self, client: &mut Client) {
		let (status, body) = self.send(client, "/authn/csrf", None).await;
		assert_eq!(status, StatusCode::OK);
		client.token = body["csrf_token"].as_str().unwrap().to_owned();
	}

	async fn login(
		&self,
		client: &mut Client,
		request: &str,
		identifier: &str,
		password: &str,
	) -> StatusCode {
		self.h.request(request, "login");
		self.send(
			client,
			&format!("/authn/requests/{request}/login"),
			Some(json!({"identifier": identifier, "password": password})),
		)
		.await
		.0
	}

	/// A client with the session of `ANA` in slot 0.
	async fn signed_in(&self) -> Client {
		let mut client = Client::default();
		self.csrf(&mut client).await;
		assert_eq!(
			self.login(&mut client, "req-seed", ANA, ANA_PASSWORD).await,
			StatusCode::OK
		);
		client
	}

	async fn session(&self, cookie: &SessionCookie) -> Session {
		let mut tx = self.h.stores.uow.begin().await.expect("begin");
		tx.sessions()
			.find_by_cookie(&cookie.hash())
			.await
			.expect("find")
			.expect("stored session")
	}
}

/// Everything but the browser is as it was.
fn assert_moved(before: &Session, after: &Session, to: &BrowserId) {
	assert_eq!(after.browser(), &to.hash(), "moved to the new browser");
	assert_eq!(after.sid(), before.sid());
	assert_eq!(after.sub(), before.sub());
	assert_eq!(after.slot(), before.slot());
	assert_eq!(after.created_at(), before.created_at());
	assert_eq!(after.auth_time(), before.auth_time());
	assert_eq!(after.last_seen_at(), before.last_seen_at());
	assert_eq!(after.cookie_hash(), before.cookie_hash());
	assert_eq!(after.acr(), before.acr());
	assert_eq!(after.closed(), before.closed());
}

// --- through the use cases ---

fn fresh() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

async fn stored(h: &FlowHarness, sid: &SessionId) -> Session {
	let mut tx = h.stores.uow.begin().await.expect("begin");
	tx.sessions()
		.find_by_id(sid)
		.await
		.expect("find")
		.expect("stored session")
}

// FR-110, FR-050, BR-007: five accounts in five slots of five lost identifiers
async fn sessions_left_under_several_identifiers_move_together_and_count_to_the_limit(
	h: FlowHarness,
) {
	let now = fresh();
	let mut sids = Vec::new();
	for slot in 0..5_u8 {
		let old = fresh();
		let sub = h.identity.add(
			&format!("cuenta{slot}@yimall.co"),
			"Clave#2026",
			harness::FakeState::Active,
			false,
		);
		sids.push(h.seed_session(&old, &sub, slot, false, 60, 0).await);
		h.copy_cookies(&old, &now);
	}
	let request = h.request("req-sixth", "");
	let mut command = h.command(&request, ANA, ANA_PASSWORD, &now, IP);
	command.browser_assigned = true;

	let outcome = h.flow.login(command).await;

	// the limit rejects the sixth account, and the identifier was assigned anyway
	assert!(
		matches!(&outcome, Err(LoginError::SessionLimitReached { sessions }) if sessions.len() == 5),
		"{outcome:?}"
	);
	for sid in &sids {
		assert_eq!(stored(&h, sid).await.browser(), &now.hash());
	}
}

// FR-047: one open session per account and browser; nothing is closed
async fn of_two_sessions_of_one_account_only_the_newest_authentication_moves(h: FlowHarness) {
	let now = fresh();
	let (first, second) = (fresh(), fresh());
	let sub = h.sub(ANA);
	let older = h.seed_session(&first, &sub, 0, false, 600, 0).await;
	let newer = h.seed_session(&second, &sub, 1, false, 60, 0).await;
	h.copy_cookies(&first, &now);
	h.copy_cookies(&second, &now);

	h.flow
		.adopt_sessions(&now.hash(), &h.cookies(&now))
		.await
		.expect("adopt");

	assert_eq!(stored(&h, &newer).await.browser(), &now.hash());
	let left = stored(&h, &older).await;
	assert_eq!(left.browser(), &first.hash(), "it stays where it was");
	assert!(left.closed().is_none());
	// a login of that account re-authenticates the moved one
	let sid = h.sign_in(ANA, ANA_PASSWORD, &now).await;
	assert_eq!(sid, newer);
}

// FR-110: the move is part of the transaction that opens the session
async fn the_move_and_the_new_session_share_one_transaction(h: FlowHarness) {
	let (old, now) = (fresh(), fresh());
	let moved = h.seed_session(&old, &h.sub(ANA), 0, false, 60, 0).await;
	h.copy_cookies(&old, &now);
	let presented = Presented::new(h.cookies(&now), vec![old.hash()]);
	let request = || IssueSession {
		sub: h.sub(LUIS),
		acr: Acr::Pwd,
		remember: false,
		browser: now.hash(),
		browser_assigned: true,
		presented: presented.clone(),
		context: RequestContext::none().with_ip(SourceIp::new(IP.parse().expect("ip"))),
		close_session: None,
		client_id: None,
	};

	let mut tx = h.stores.uow.begin().await.expect("begin");
	let issued = issue_session(tx.as_mut(), request(), h.now())
		.await
		.expect("issue");
	assert!(matches!(issued, Issued::Ready { .. }));
	drop(tx);
	assert_eq!(stored(&h, &moved).await.browser(), &old.hash());

	let mut tx = h.stores.uow.begin().await.expect("begin");
	let issued = issue_session(tx.as_mut(), request(), h.now())
		.await
		.expect("issue");
	let Issued::Ready { session, .. } = issued else {
		panic!("not issued")
	};
	tx.commit().await.expect("commit");
	assert_eq!(stored(&h, &moved).await.browser(), &now.hash());
	assert_eq!(session.slot().index(), 1);
}

// lock order by browser hash: two requests presenting the same cookies
async fn two_browsers_moving_the_same_sessions_at_once_do_not_deadlock(h: FlowHarness) {
	for round in 0..10 {
		let (a, b) = (fresh(), fresh());
		let first = h
			.seed_session(&a, &harness::sub_of(40 + round), 0, false, 60, 0)
			.await;
		let second = h
			.seed_session(&b, &harness::sub_of(60 + round), 1, false, 60, 0)
			.await;
		let (x, y) = (fresh(), fresh());
		for target in [&x, &y] {
			h.copy_cookies(&a, target);
			h.copy_cookies(&b, target);
		}
		let (x_hash, y_hash) = (x.hash(), y.hash());
		let (x_cookies, y_cookies) = (h.cookies(&x), h.cookies(&y));
		let (one, two) = tokio::join!(
			h.flow.adopt_sessions(&x_hash, &x_cookies),
			h.flow.adopt_sessions(&y_hash, &y_cookies),
		);
		one.expect("first");
		two.expect("second");
		for sid in [&first, &second] {
			let browser = stored(&h, sid).await.browser().clone();
			assert!(browser == x_hash || browser == y_hash);
		}
	}
}

// the identifier is not handed out if the sessions could not move
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_move_answers_503_without_the_new_identifier() {
	let backend = MemoryBackend::new();
	let store = backend.store();
	let api = Api::new(FlowHarness::new(backend.stores()));
	let mut client = api.signed_in().await;
	let cookie = client.session_cookie(0);
	let old = client.browser();
	client.lose_browser_cookie();
	store.fail_next_commit();

	let (status, _) = api.send(&mut client, "/authn/csrf", None).await;

	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(!client.jar.contains_key(BROWSER));
	assert_eq!(api.session(&cookie).await.browser(), &old.hash());
}

// FR-110: `GET /authn/csrf` is where a browser usually gets its new identifier
async fn the_csrf_route_moves_the_presented_sessions_to_the_browser_it_assigns(h: FlowHarness) {
	let api = Api::new(h);
	let mut client = api.signed_in().await;
	let cookie = client.session_cookie(0);
	let before = api.session(&cookie).await;
	let old = client.browser();
	client.lose_browser_cookie();
	api.h.advance(MIN);

	api.csrf(&mut client).await;

	assert_ne!(client.browser().hash(), old.hash());
	assert_moved(&before, &api.session(&cookie).await, &client.browser());
}

// FR-110: the identifier is assigned even if the request fails
async fn a_failed_login_that_assigns_a_browser_still_moves_the_presented_sessions(h: FlowHarness) {
	let api = Api::new(h);
	let mut client = api.signed_in().await;
	let cookie = client.session_cookie(0);
	let before = api.session(&cookie).await;
	client.lose_browser_cookie();

	let status = api.login(&mut client, "req-bad", LUIS, "wrong").await;

	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_moved(&before, &api.session(&cookie).await, &client.browser());
}

// FR-110, BR-007
async fn a_login_that_assigns_a_browser_opens_the_session_beside_the_moved_ones(h: FlowHarness) {
	let api = Api::new(h);
	let mut client = api.signed_in().await;
	let cookie = client.session_cookie(0);
	let before = api.session(&cookie).await;
	client.lose_browser_cookie();

	let status = api
		.login(&mut client, "req-luis", LUIS, LUIS_PASSWORD)
		.await;

	assert_eq!(status, StatusCode::OK);
	assert_moved(&before, &api.session(&cookie).await, &client.browser());
	let luis = api.session(&client.session_cookie(1)).await;
	assert_eq!(luis.browser(), &client.browser().hash());
}

// FR-110: both recovery routes that assign an identifier
async fn the_recovery_routes_that_assign_a_browser_move_the_presented_sessions(h: FlowHarness) {
	let api = Api::new(h);
	let mut client = api.signed_in().await;
	let cookie = client.session_cookie(0);
	let before = api.session(&cookie).await;
	api.h.request("req-rec", "");

	client.lose_browser_cookie();
	let (status, _) = api
		.send(
			&mut client,
			"/authn/requests/req-rec/recovery",
			Some(json!({"identifier": LUIS})),
		)
		.await;
	assert_eq!(status, StatusCode::OK);
	assert_moved(&before, &api.session(&cookie).await, &client.browser());

	client.lose_browser_cookie();
	let (status, _) = api
		.send(
			&mut client,
			"/authn/requests/req-rec/recovery/code",
			Some(json!({"identifier": LUIS, "code": "000000x"})),
		)
		.await;
	assert_ne!(status, StatusCode::OK);
	assert_moved(&before, &api.session(&cookie).await, &client.browser());
}

// FR-110 only speaks of the moment an identifier is assigned
async fn a_request_that_keeps_its_browser_cookie_moves_nothing(h: FlowHarness) {
	let api = Api::new(h);
	let holder = api.signed_in().await;
	let cookie = holder.session_cookie(0);
	let mut other = Client::default();
	api.csrf(&mut other).await;
	other.jar.insert(
		format!("{SESSION}0"),
		holder.jar[&format!("{SESSION}0")].clone(),
	);

	api.csrf(&mut other).await;
	api.login(&mut other, "req-bad", LUIS, "wrong").await;

	assert_eq!(
		api.session(&cookie).await.browser(),
		&holder.browser().hash()
	);
}

// FR-110: «cookies de sesión válidas»
async fn only_valid_sessions_proven_by_their_own_slot_cookie_move(h: FlowHarness) {
	let api = Api::new(h);
	let holder = api.signed_in().await;
	let cookie = holder.session_cookie(0);

	// the value of slot 0 presented as the cookie of slot 3 proves nothing
	let value = holder.only_slot(0).split_once('=').unwrap().1.to_owned();
	let mut forger = Client::default();
	forger.jar.insert(format!("{SESSION}3"), value.clone());
	api.csrf(&mut forger).await;
	assert_eq!(
		api.session(&cookie).await.browser(),
		&holder.browser().hash()
	);

	// an expired session does not move
	api.h.advance(31 * MIN);
	let mut late = Client::default();
	late.jar.insert(format!("{SESSION}0"), value);
	api.csrf(&mut late).await;
	assert_eq!(
		api.session(&cookie).await.browser(),
		&holder.browser().hash()
	);
}
