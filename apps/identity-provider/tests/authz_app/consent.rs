//! `consent-and-grants` in the composed app: a third party client gets a code
//! only after the screen, the revocation of the grant ends its tokens, and the
//! lifecycle of the client and `audit-and-security` are connected.

use identity_provider::audit_and_security::domain::Subject as AuditSubject;

use super::*;

/// What the third party client asks for by default.
pub(super) const ASKED: [(&str, &str); 2] = [
	("scope", "openid profile email offline_access"),
	("prompt", "consent"),
];

pub(super) async fn third_party(app: &App) -> Registered {
	register(
		&app.router,
		app.administrator().await,
		json!({
			"application_type": "web",
			"client_name": "Tienda <externa>",
			"client_uri": "https://app.yimall.co/",
			"redirect_uris": [CB],
			"grant_types": ["authorization_code", "refresh_token"],
			"token_endpoint_auth_method": "client_secret_basic",
			"scope": "openid profile email offline_access",
		}),
		false,
	)
	.await
}

/// The form of a consent screen with a decision.
fn consent_form(screen: &Reply, decision: &str) -> String {
	encode(&[
		("csrf_token", screen.hidden("csrf_token")),
		("shown_to", screen.hidden("shown_to")),
		("decision", decision),
	])
}

impl Browser<'_> {
	/// Signs in on the screen of a request, unless there is a session already.
	pub(super) async fn log_in(&mut self, id: &str) -> Reply {
		let back = format!("/authorize/resume/{id}");
		let screen = self.get(&format!("/signin/requests/{id}")).await;
		if screen.status == StatusCode::SEE_OTHER {
			assert_eq!(screen.location(), back);
			return self.get(&back).await;
		}
		self.sign_in_as(EMAIL, id, &screen).await;
		self.get(&back).await
	}

	/// Posts the sign-in screen of a request, wherever the request is now.
	pub(super) async fn sign_in_as(&mut self, email: &str, id: &str, screen: &Reply) {
		assert_eq!(screen.status, StatusCode::OK, "{}", screen.text);
		let form = encode(&[
			("csrf_token", screen.hidden("csrf_token")),
			("identifier", email),
			("password", PASSWORD),
		]);
		let uri = format!("/signin/requests/{id}/login");
		let signed = self.send(Method::POST, &uri, Some(form)).await;
		assert_eq!(signed.status, StatusCode::OK, "{}", signed.text);
	}

	/// Posts the consent screen that was shown.
	async fn post_consent(&mut self, id: &str, screen: &Reply, decision: &str) -> Reply {
		assert_eq!(screen.status, StatusCode::OK, "{}", screen.text);
		let form = consent_form(screen, decision);
		let uri = format!("/consent/requests/{id}");
		self.send(Method::POST, &uri, Some(form)).await
	}

	/// The answer of the consent screen, back in `authorization`.
	pub(super) async fn answer(&mut self, id: &str, decision: &str) -> Reply {
		let uri = format!("/consent/requests/{id}");
		let screen = self.get(&uri).await;
		let done = self.post_consent(id, &screen, decision).await;
		assert_eq!(done.status, StatusCode::OK, "{}", done.text);
		assert_eq!(done.refresh(), format!("/authorize/consent/{id}"));
		self.get(&format!("/authorize/consent/{id}")).await
	}
}

impl App {
	pub(super) async fn exchange_for(&self, client: &Registered, code: &str) -> Value {
		let reply = self
			.token(
				client,
				&[
					("grant_type", "authorization_code"),
					("code", code),
					("redirect_uri", CB),
					("code_verifier", VERIFIER),
				],
			)
			.await;
		assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
		reply.json()
	}

	/// A token of Ana for a first party client, the only ones that operate the
	/// API of the user (FR-057).
	async fn own_token(&self) -> String {
		let mut browser = Browser::new(&self.router);
		let code = browser.sign_in(&self.web.id).await;
		let tokens = self.exchange(&code).await.json();
		text(&tokens, "access_token").to_owned()
	}

	pub(super) async fn as_user(&self, method: Method, uri: &str, token: &str) -> Reply {
		let bearer = format!("Bearer {token}");
		let headers = [("authorization", bearer.as_str())];
		send(&self.router, method, uri, &headers, String::new()).await
	}

	pub(super) async fn relay_consent(&self) {
		let authorization = self.authorization.as_ref().expect("enabled");
		let relay = authorization.consent().outbox_relay();
		while relay.poll_once().await.expect("relay").progress() {}
	}

	/// The third party clients with a grant or active tokens of the user. The
	/// first party client of `own_token` is one too (BR-015): left out.
	async fn members(&self, sub: &str) -> Vec<String> {
		let sub = AuditSubject::parse(sub).unwrap();
		let mut found: Vec<String> = self
			.audit
			.adapters
			.membership
			.clients_of(&sub)
			.await
			.unwrap()
			.iter()
			.map(|client| client.as_str().to_owned())
			.filter(|client| *client != self.web.id)
			.collect();
		found.sort();
		found
	}

	pub(super) async fn is_active(&self, token: &str) -> bool {
		self.introspect(token).await["active"] == true
	}
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
	value[name].as_str().unwrap_or_else(|| panic!("{value}"))
}

/// US-001 to US-008, US-010 and US-011, with the real adapters.
async fn whole_flow(app: &App) {
	let shop = third_party(app).await;
	let mut browser = Browser::new(&app.router);

	// Rejected: the client gets `access_denied` and nothing is granted.
	let id = browser.authorize(&shop.id, &ASKED).await;
	let sent = browser.log_in(&id).await;
	assert_eq!(sent.status, StatusCode::SEE_OTHER, "{}", sent.text);
	assert_eq!(sent.location(), format!("/consent/requests/{id}"));
	let denied = browser.answer(&id, "reject").await;
	assert_eq!(denied.param("error").as_deref(), Some("access_denied"));

	// Accepted: a code whose tokens carry what was consented.
	let id = browser.authorize(&shop.id, &ASKED).await;
	browser.log_in(&id).await;
	let screen = browser.get(&format!("/consent/requests/{id}")).await;
	assert!(screen.text.contains("Tienda &lt;externa&gt;"));
	assert!(screen.text.contains("acceso cuando no estás presente"));
	// Another browser cannot see it, not even with the address.
	let stranger = Browser::new(&app.router)
		.get(&format!("/consent/requests/{id}"))
		.await;
	assert_eq!(stranger.status, StatusCode::BAD_REQUEST);
	assert!(!stranger.text.contains("Tienda"));
	let answer = browser.answer(&id, "accept").await;
	let code = answer
		.param("code")
		.unwrap_or_else(|| panic!("{} {}", answer.location(), answer.text));
	let tokens = app.exchange_for(&shop, &code).await;
	let access = text(&tokens, "access_token").to_owned();
	let refresh = text(&tokens, "refresh_token").to_owned();
	let sub = text(&claims(&access), "sub").to_owned();
	assert!(app.is_active(&access).await);

	// Remembered: with a session and without `prompt` no screen is shown.
	let covered = [("scope", "openid email")];
	let id = browser.authorize(&shop.id, &covered).await;
	let sent = browser.log_in(&id).await;
	assert!(sent.param("code").is_some(), "{}", sent.location());
	// `claims` that are not in the grant ask again, only for them.
	let more = [
		("scope", "openid email"),
		("claims", r#"{"userinfo":{"birthdate":null}}"#),
	];
	let id = browser.authorize(&shop.id, &more).await;
	let sent = browser.log_in(&id).await;
	assert_eq!(sent.location(), format!("/consent/requests/{id}"));
	let screen = browser.get(&format!("/consent/requests/{id}")).await;
	assert_eq!(
		screen.text.matches("acceso a ").count(),
		1,
		"{}",
		screen.text
	);
	assert!(screen.text.contains("acceso a tu fecha de nacimiento"));
	let answer = browser.answer(&id, "accept").await;
	let code = answer.param("code").expect("a code");
	let with_claim = app.exchange_for(&shop, &code).await;
	let info = app.userinfo(text(&with_claim, "access_token")).await.json();
	assert!(info["birthdate"].is_string(), "{info}");
	// Covered now: the code comes without the screen.
	let id = browser.authorize(&shop.id, &more).await;
	let sent = browser.log_in(&id).await;
	assert!(sent.param("code").is_some(), "{}", sent.location());

	// The user sees it, and `audit-and-security` counts it.
	let own = app.own_token().await;
	let listed = app.as_user(Method::GET, "/consent/grants", &own).await;
	assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
	let grant = &listed.json()["grants"][0];
	assert_eq!(grant["client_id"], shop.id.as_str());
	assert_eq!(grant["client_name"], "Tienda <externa>");
	assert_eq!(
		grant["scopes"],
		json!(["email", "offline_access", "openid", "profile"])
	);
	assert_eq!(grant["claims"], json!(["birthdate"]));
	assert_eq!(app.members(&sub).await, [shop.id.as_str()]);
	// Not an administrator.
	let admin = format!("/admin/consent/grants?sub={sub}");
	let refused = app.as_user(Method::GET, &admin, &access).await;
	assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);

	// FR-035: revoking ends the tokens and the refresh families of the pair.
	let grant = format!("/consent/grants/{}", shop.id);
	let gone = app.as_user(Method::DELETE, &grant, &own).await;
	assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
	app.relay_consent().await;
	assert!(!app.is_active(&access).await);
	let rotate = [("grant_type", "refresh_token"), ("refresh_token", &refresh)];
	let refused = app.token(&shop, &rotate).await;
	assert_eq!(refused.json()["error"], "invalid_grant");
	let late = app.as_user(Method::GET, "/consent/grants", &access).await;
	assert_eq!(late.status, StatusCode::UNAUTHORIZED);
	assert!(app.members(&sub).await.is_empty());
	let id = browser.authorize(&shop.id, &covered).await;
	let sent = browser.log_in(&id).await;
	assert_eq!(sent.location(), format!("/consent/requests/{id}"));

	// FR-054: the central copy has it, with its user and its client.
	let events = app.admin("/admin/security-events").await;
	let copied: Vec<&Value> = events["events"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|event| event["source_context"] == "consent-and-grants")
		.collect();
	assert_eq!(copied.len(), 1, "{events}");
	assert_eq!(copied[0]["event_type"], "grant_revoked");
	assert_eq!(copied[0]["sub"], sub.as_str());
	assert_eq!(copied[0]["client_id"], shop.id.as_str());
}

/// FR-012, FR-019: one browser, two accounts. What a user accepted is only
/// theirs, although the request was delivered to another user meanwhile.
async fn switched_user(app: &App) {
	let shop = third_party(app).await;

	// Luis signs in while the screen of Ana is open.
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&shop.id, &ASKED).await;
	let sign_in = browser.get(&format!("/signin/requests/{id}")).await;
	browser.log_in(&id).await;
	let of_ana = browser.get(&format!("/consent/requests/{id}")).await;
	browser.sign_in_as(OTHER_EMAIL, &id, &sign_in).await;
	let refused = browser.post_consent(&id, &of_ana, "accept").await;
	assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.text);
	let nothing = browser.get(&format!("/authorize/consent/{id}")).await;
	assert_eq!(nothing.param("code"), None, "{}", nothing.location());
	// Luis sees his own screen and decides.
	let answer = browser.answer(&id, "accept").await;
	let code = answer.param("code").expect("a code");
	let tokens = app.exchange_for(&shop, &code).await;
	let info = app.userinfo(text(&tokens, "access_token")).await.json();
	assert_eq!(info["email"], OTHER_EMAIL);

	// Luis signs in after Ana accepted, before the way back.
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&shop.id, &ASKED).await;
	let sign_in = browser.get(&format!("/signin/requests/{id}")).await;
	browser.log_in(&id).await;
	let of_ana = browser.get(&format!("/consent/requests/{id}")).await;
	let accepted = browser.post_consent(&id, &of_ana, "accept").await;
	assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
	browser.sign_in_as(OTHER_EMAIL, &id, &sign_in).await;
	for uri in ["/consent/requests", "/authorize/consent"] {
		let reply = browser.get(&format!("{uri}/{id}")).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{uri}");
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consent_is_only_of_the_user_who_gave_it_in_memory() {
	switched_user(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consent_is_only_of_the_user_who_gave_it_on_postgresql() {
	on_own_database("consent users", |url| async move {
		switched_user(&compose(Some(url), true).await).await;
	})
	.await;
}

/// BR-012, decision C-03: only the token of a user directed to this Identity
/// Provider operates the API.
#[tokio::test(flavor = "multi_thread")]
async fn other_tokens_do_not_operate_the_api_of_the_user() {
	let app = compose(None, true).await;
	let machine = [
		("grant_type", "client_credentials"),
		("scope", "ssf.manage"),
	];
	let machine = app.token(&app.web, &machine).await.json();
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&app.web.id, &[("scope", "email")]).await;
	let code = browser.log_in(&id).await.param("code").expect("a code");
	let only_api = app.exchange_for(&app.web, &code).await;
	for token in [
		text(&machine, "access_token"),
		text(&only_api, "access_token"),
		"unknown",
		ADMIN,
	] {
		let reply = app.as_user(Method::GET, "/consent/grants", token).await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{}", reply.text);
		assert_eq!(reply.json()["error"], "unauthenticated");
	}
}

/// US-010: FR-040, FR-042 and FR-051 through the outbox of `client-registry`.
async fn client_notices(app: &App) {
	let shop = third_party(app).await;
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&shop.id, &ASKED).await;
	browser.log_in(&id).await;
	let answer = browser.answer(&id, "accept").await;
	let code = answer.param("code").expect("a code");
	let tokens = app.exchange_for(&shop, &code).await;
	let access = text(&tokens, "access_token").to_owned();
	let sub = text(&claims(&access), "sub").to_owned();

	// First party: no screen, and the grant is kept (FR-051).
	app.admin_client(&shop.id, "promote").await;
	app.relay_registry().await;
	assert_eq!(app.members(&sub).await, [shop.id.as_str()]);
	let id = browser.authorize(&shop.id, &ASKED).await;
	let sent = browser.log_in(&id).await;
	assert!(sent.param("code").is_some(), "{}", sent.location());

	app.admin_client(&shop.id, "demote").await;
	app.relay_registry().await;
	let own = app.own_token().await;
	let own = app.as_user(Method::GET, "/consent/grants", &own).await;
	assert_eq!(own.json()["grants"].as_array().unwrap().len(), 1);

	app.admin_client(&shop.id, "revoke").await;
	app.relay_registry().await;
	app.relay_consent().await;
	assert!(app.members(&sub).await.is_empty());
	let events = app.admin("/admin/security-events").await;
	let revoked = events["events"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|event| event["event_type"] == "grant_revoked")
		.count();
	assert_eq!(revoked, 1, "{events}");
	// Repeated deliveries find nothing to do.
	app.relay_registry().await;
}

/// The relay and the purge start and stop.
async fn background_tasks(app: &App) {
	let consent = app.authorization.as_ref().expect("enabled").consent();
	let relay = consent.spawn_outbox_relay(Duration::from_millis(5));
	let purge = consent.spawn_background();
	relay.shutdown().await;
	purge.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_third_party_client_needs_the_consent_of_the_user_in_memory() {
	let app = compose(None, true).await;
	whole_flow(&app).await;
	background_tasks(&app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_third_party_client_needs_the_consent_of_the_user_on_postgresql() {
	on_own_database("consent", |url| async move {
		let app = compose(Some(url), true).await;
		whole_flow(&app).await;
		background_tasks(&app).await;
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lifecycle_of_a_client_reaches_its_grants_in_memory() {
	client_notices(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lifecycle_of_a_client_reaches_its_grants_on_postgresql() {
	on_own_database("consent notices", |url| async move {
		client_notices(&compose(Some(url), true).await).await;
	})
	.await;
}

/// FR-045, FR-046 (BR-011): what stalls is given up on, and nothing is saved.
async fn stalled(app: &App, server: &DatabaseConnection) {
	let shop = third_party(app).await;
	for table in [CLIENTS, SESSIONS, "idp_authorization.pending_requests"] {
		let mut browser = Browser::new(&app.router);
		let id = browser.authorize(&shop.id, &ASKED).await;
		browser.log_in(&id).await;
		let uri = format!("/consent/requests/{id}");
		let screen = browser.get(&uri).await;
		let form = consent_form(&screen, "accept");
		let lock = stall(server, table).await;
		let shown = answered(table, browser.get(&uri)).await;
		assert_eq!(shown.status, StatusCode::SERVICE_UNAVAILABLE, "{table}");
		let posted = answered(table, browser.send(Method::POST, &uri, Some(form.clone()))).await;
		assert_eq!(posted.status, StatusCode::SERVICE_UNAVAILABLE, "{table}");
		lock.rollback().await.unwrap();
		// Still undecided: the same screen can be answered.
		let done = browser.send(Method::POST, &uri, Some(form)).await;
		assert_eq!(done.status, StatusCode::OK, "{table}: {}", done.text);
	}
	// The decision itself.
	let mut browser = Browser::new(&app.router);
	let back = browser.until_return(&shop.id).await;
	let lock = stall(server, "idp_consent_and_grants.grants").await;
	let id = back.rsplit('/').next().unwrap();
	let answer = answered("grants", browser.get(&format!("/consent/requests/{id}"))).await;
	// With `prompt=consent` the grant is not needed to show the screen.
	assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
	let id = browser.authorize(&shop.id, &[("scope", "openid")]).await;
	let answer = answered("grants", browser.log_in(&id)).await;
	assert_eq!(
		answer.param("error").as_deref(),
		Some("temporarily_unavailable"),
		"{}",
		answer.location()
	);
	lock.rollback().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_dependency_of_consent_fails_closed_on_postgresql() {
	on_own_database("consent stalls", |url| async move {
		let server = Database::connect(url.as_str())
			.await
			.map_err(|_| "cannot connect")
			.unwrap();
		let app = compose(Some(url), true).await;
		stalled(&app, &server).await;
	})
	.await;
}

/// The 95th percentile, in milliseconds, of the answers to these requests of a
/// browser, sent at 50 per second whether or not the previous ones finished.
async fn p95(
	browser: &Browser<'_>,
	requests: Vec<(String, Option<String>)>,
	expected: StatusCode,
) -> f64 {
	let mut ticks = tokio::time::interval(Duration::from_millis(20));
	let mut calls = tokio::task::JoinSet::new();
	for (uri, form) in requests {
		ticks.tick().await;
		let (router, cookies) = (browser.router.clone(), browser.cookies.clone());
		calls.spawn(async move {
			let mut browser = Browser {
				router: &router,
				cookies,
			};
			let method = if form.is_some() {
				Method::POST
			} else {
				Method::GET
			};
			let start = std::time::Instant::now();
			let reply = browser.send(method, &uri, form).await;
			let elapsed = start.elapsed();
			assert_eq!(reply.status, expected, "{uri}: {}", reply.text);
			elapsed.as_secs_f64() * 1_000.0
		});
	}
	let mut times = calls.join_all().await;
	times.sort_by(f64::total_cmp);
	times[times.len() * 95 / 100]
}

/// NFR-001, NFR-002. It depends on the load of the machine, so it runs apart:
/// `cargo test --test authz_app -- --ignored --nocapture at_fifty`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement: run it alone"]
async fn at_fifty_requests_per_second_the_answers_are_on_time() {
	const REQUESTS: usize = 500;
	on_own_database("the load", |url| async move {
		let app = compose(Some(url), true).await;
		let shop = third_party(&app).await;
		let mut browser = Browser::new(&app.router);
		// A grant that does not cover what is asked later: it is read.
		let id = browser.authorize(&shop.id, &[("scope", "openid")]).await;
		browser.log_in(&id).await;
		browser.answer(&id, "accept").await;
		let mut ids = Vec::new();
		for _ in 0..REQUESTS {
			let id = browser.authorize(&shop.id, &ASKED[..1]).await;
			let entry = browser.get(&format!("/signin/requests/{id}")).await;
			assert_eq!(entry.status, StatusCode::SEE_OTHER);
			ids.push(id);
		}
		let get = |path: &str| {
			ids.iter()
				.map(|id| (format!("{path}/{id}"), None))
				.collect::<Vec<_>>()
		};
		// The whole return to `authorization`, of which the decision is a part.
		let decision = p95(&browser, get("/authorize/resume"), StatusCode::SEE_OTHER).await;
		let screen = p95(&browser, get("/consent/requests"), StatusCode::OK).await;
		let mut posts = Vec::new();
		for id in &ids {
			let uri = format!("/consent/requests/{id}");
			let form = consent_form(&browser.get(&uri).await, "accept");
			posts.push((uri, Some(form)));
		}
		let accept = p95(&browser, posts, StatusCode::OK).await;
		println!("p95 ms: decision {decision:.1}, screen {screen:.1}, accept {accept:.1}");
		assert!(decision <= 50.0 && screen <= 200.0 && accept <= 200.0);
	})
	.await;
}

/// US-008 (FR-038, FR-039) and US-010 of `identity-and-accounts`: the grants
/// of an account stay during the grace and go with its data.
async fn erased_account(app: &App) {
	let shop = third_party(app).await;
	let mut browser = Browser::new(&app.router);
	let id = browser.authorize(&shop.id, &ASKED).await;
	browser.log_in(&id).await;
	let code = browser.answer(&id, "accept").await.param("code").unwrap();
	let tokens = app.exchange_for(&shop, &code).await;
	let access = text(&tokens, "access_token").to_owned();
	let sub = text(&claims(&access), "sub").to_owned();
	let granted = async || {
		let listed = app.admin(&format!("/admin/consent/grants?sub={sub}")).await;
		listed.to_string().contains(shop.id.as_str())
	};
	let deliver = async || {
		let relay = app.identity.outbox_relay();
		while relay.poll_once().await.expect("relay").progress() {}
	};

	let administrator = app.administrator().await;
	let uri = format!("/admin/accounts/{sub}");
	let deleted = app.as_user(Method::DELETE, &uri, administrator).await;
	assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
	deliver().await;
	assert!(!app.is_active(&access).await);
	assert!(granted().await, "kept during the grace");

	app.identity_clock.advance_secs(30 * 86_400);
	let erase = app.identity.adapters.erase_due_accounts();
	assert_eq!(erase.run_once().await.unwrap(), 1);
	deliver().await;
	assert!(!granted().await, "gone with the account");
	let again = app.as_user(Method::DELETE, &uri, administrator).await;
	assert_eq!(again.status, StatusCode::NOT_FOUND, "{}", again.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_grants_of_an_account_go_with_its_data_in_memory() {
	erased_account(&compose(None, true).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_grants_of_an_account_go_with_its_data_on_postgresql() {
	on_own_database("erased account", |url| async {
		erased_account(&compose(Some(url), true).await).await;
	})
	.await;
}
