//! HTML screens of the sign-in flow (BR-021, NFR-008, NFR-009, NFR-011). The
//! client behaves as a browser without JavaScript: it keeps the cookies and
//! only submits the forms it finds in the pages, with their hidden fields. In
//! memory only: the storage is covered by the flow suites.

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
use axum::extract::{ConnectInfo, Request as AxumRequest};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::IntoResponse;
use backends::MemoryBackend;
use harness::{
	ANA, ANA_PASSWORD, ENROLL_CODE, FakeState, FlowHarness, LUIS, LUIS_PASSWORD, TOTP_CODE,
};
use http_body_util::BodyExt;
use identity_provider::authentication::application::ports::{
	AuthenticationOutcome, PendingRequestId, RequestedLogout,
};
use identity_provider::authentication::application::ports::{
	EmailContent, FactorKind, NoUserResult,
};
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router, build_router_guarding_sign_in,
};
use tower::ServiceExt;
use url::form_urlencoded;

const ORIGIN: &str = "https://idp.yimall.co";
const PEER: &str = "203.0.113.5:44321";

fn state(h: &FlowHarness) -> AuthnHttpState {
	AuthnHttpState::new(
		h.flow.clone(),
		h.second_factor.clone(),
		AllowedOrigin::from_issuer(ORIGIN).unwrap(),
	)
	.with_recovery(h.recovery.clone())
}

fn app() -> (FlowHarness, Router) {
	let h = FlowHarness::new(MemoryBackend::new().stores());
	let router = build_router(state(&h));
	(h, router)
}

struct Page {
	status: StatusCode,
	headers: HeaderMap,
	html: String,
}

/// A form of a page: where it posts and its hidden fields.
#[derive(Debug, Clone)]
struct Form {
	action: String,
	hidden: BTreeMap<String, String>,
	html: String,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
	let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
	let end = tag[start..].find('"')?;
	Some(tag[start..start + end].to_owned())
}

impl Page {
	fn forms(&self) -> Vec<Form> {
		self.html
			.split("<form ")
			.skip(1)
			.map(|rest| {
				let inner = &rest[..rest.find("</form>").expect("closed form")];
				let open = format!(" {}", &inner[..inner.find('>').unwrap()]);
				assert_eq!(attribute(&open, "method").as_deref(), Some("post"));
				let hidden = inner
					.split("<input ")
					.skip(1)
					.map(|input| format!(" {}", &input[..input.find('>').unwrap()]))
					.filter(|tag| attribute(tag, "type").as_deref() == Some("hidden"))
					.map(|tag| {
						(
							attribute(&tag, "name").unwrap(),
							attribute(&tag, "value").unwrap(),
						)
					})
					.collect();
				Form {
					action: attribute(&open, "action").unwrap(),
					hidden,
					html: inner.to_owned(),
				}
			})
			.collect()
	}

	/// The form that posts to the action ending in `suffix`, with `factor` if
	/// given.
	fn form(&self, suffix: &str, factor: Option<&str>) -> Form {
		self.forms()
			.into_iter()
			.find(|form| {
				form.action.ends_with(suffix)
					&& factor.is_none_or(|f| form.hidden.get("factor").is_some_and(|v| v == f))
			})
			.unwrap_or_else(|| panic!("no form {suffix} {factor:?} in {}", self.html))
	}

	fn has_form(&self, suffix: &str) -> bool {
		self.forms()
			.iter()
			.any(|form| form.action.ends_with(suffix))
	}

	/// Every screen: Spanish, no script nor inline style, strict policy, not
	/// cached, one heading and every field with its label.
	fn assert_screen(&self) {
		assert_eq!(
			self.headers[header::CONTENT_TYPE],
			"text/html; charset=utf-8"
		);
		assert_eq!(self.headers[header::CACHE_CONTROL], "no-store");
		assert_eq!(
			self.headers[header::CONTENT_SECURITY_POLICY],
			"default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'; \
			 frame-ancestors 'none'"
		);
		assert_eq!(self.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
		assert_eq!(self.headers[header::REFERRER_POLICY], "no-referrer");
		assert!(self.headers.contains_key(header::STRICT_TRANSPORT_SECURITY));
		let html = &self.html;
		assert!(
			html.starts_with("<!doctype html>\n<html lang=\"es\">"),
			"{html}"
		);
		assert!(!html.contains("<script") && !html.contains("<style"));
		assert!(!html.contains(" style=") && !html.contains(" onclick="));
		assert_eq!(html.matches("<h1>").count(), 1);
		// docs/brand/DESIGN.md: the official logo, never the name typeset
		assert!(
			html.contains("<header class=\"brand\"><svg role=\"img\" aria-label=\"Yimall\" "),
			"{html}"
		);
		assert_eq!(html.matches("aria-label=\"Yimall\"").count(), 1);
		for input in html.split("<input ").skip(1) {
			let tag = format!(" {}", &input[..input.find('>').unwrap()]);
			let kind = attribute(&tag, "type").unwrap();
			if matches!(kind.as_str(), "text" | "email" | "password") {
				let id = attribute(&tag, "id").expect("id");
				assert!(html.contains(&format!("<label for=\"{id}\">")), "{id}");
			}
		}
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

	fn cookie_header(&self) -> String {
		self.cookies
			.iter()
			.map(|(name, value)| format!("{name}={value}"))
			.collect::<Vec<_>>()
			.join("; ")
	}

	async fn send(
		&mut self,
		method: Method,
		uri: &str,
		headers: &[(&str, &str)],
		body: String,
	) -> Page {
		let mut builder = Request::builder().method(method).uri(uri);
		if !self.cookies.is_empty() {
			builder = builder.header(header::COOKIE, self.cookie_header());
		}
		for (name, value) in headers {
			builder = builder.header(*name, *value);
		}
		let mut request = builder.body(Body::from(body)).unwrap();
		request
			.extensions_mut()
			.insert(ConnectInfo(PEER.parse::<SocketAddr>().unwrap()));
		let response = self.router.clone().oneshot(request).await.unwrap();
		let (parts, body) = response.into_parts();
		let bytes = body.collect().await.unwrap().to_bytes();
		for line in parts.headers.get_all(header::SET_COOKIE) {
			let line = line.to_str().unwrap();
			let (name, value) = line.split(';').next().unwrap().split_once('=').unwrap();
			if line.contains("Max-Age=0") {
				self.cookies.remove(name);
			} else {
				self.cookies.insert(name.to_owned(), value.to_owned());
			}
		}
		Page {
			status: parts.status,
			headers: parts.headers,
			html: String::from_utf8(bytes.to_vec()).unwrap(),
		}
	}

	async fn open(&mut self, request: &str) -> Page {
		self.send(
			Method::GET,
			&format!("/signin/requests/{request}"),
			&[],
			String::new(),
		)
		.await
	}

	/// A native form post under `Referrer-Policy: no-referrer`: the browser
	/// sends `Origin: null` and says the request is same-origin.
	async fn submit(&mut self, form: &Form, fields: &[(&str, &str)]) -> Page {
		let mut body = form_urlencoded::Serializer::new(String::new());
		for (name, value) in &form.hidden {
			body.append_pair(name, value);
		}
		for (name, value) in fields {
			assert!(
				form.html.contains(&format!("name=\"{name}\"")),
				"the form has no field {name}"
			);
			body.append_pair(name, value);
		}
		let body = body.finish();
		self.send(
			Method::POST,
			&form.action,
			&[
				("origin", "null"),
				("sec-fetch-site", "same-origin"),
				("content-type", "application/x-www-form-urlencoded"),
			],
			body,
		)
		.await
	}

	async fn login(&mut self, page: &Page, identifier: &str, password: &str) -> Page {
		let form = page.form("/login", None);
		self.submit(&form, &[("identifier", identifier), ("password", password)])
			.await
	}

	async fn cancel(&mut self, page: &Page) -> Page {
		let form = page.form("/cancel", None);
		self.submit(&form, &[]).await
	}

	fn has_session(&self) -> bool {
		self.cookies
			.keys()
			.any(|name| name.starts_with("__Host-idp_session_"))
	}
}

/// A refresh and a link: a redirect would be blocked by `form-action 'self'`.
fn assert_goes_back(page: &Page, id: &str) {
	let location = format!("/authorize/resume/{id}");
	let refresh = format!("<meta http-equiv=\"refresh\" content=\"0; url={location}\">");
	assert!(page.html.contains(&refresh), "{}", page.html);
	assert!(
		page.html
			.contains(&format!("<a href=\"{location}\">Continuar</a>"))
	);
}

fn delivered(h: &FlowHarness, id: &PendingRequestId) -> Vec<AuthenticationOutcome> {
	h.authorization.delivered(id)
}

/// The last one; the recovery mails after answering.
async fn mailed_code(h: &FlowHarness) -> String {
	h.recovery.finish_deliveries().await;
	h.mail
		.sent()
		.into_iter()
		.rev()
		.find_map(|message| match message.content {
			EmailContent::OneTimeCode { code, .. } => Some(code.expose().to_owned()),
			EmailContent::SecurityNotice(_) => None,
		})
		.expect("a code was sent")
}

// FR-022, FR-026, FR-046, BR-021: login with password, no JavaScript
#[tokio::test]
async fn the_password_login_works_with_plain_forms() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let page = browser.open("req-1").await;
	assert_eq!(page.status, StatusCode::OK);
	page.assert_screen();
	assert!(page.html.contains("Recordarme"));
	assert!(page.has_form("/login") && page.has_form("/cancel"));
	let done = browser.login(&page, ANA, ANA_PASSWORD).await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	done.assert_screen();
	assert!(done.html.contains("Has iniciado sesión"));
	assert!(!done.html.contains(ANA_PASSWORD));
	assert!(browser.has_session());
	assert!(matches!(
		delivered(&h, &id).as_slice(),
		[AuthenticationOutcome::Authenticated(_)]
	));

	// The page goes back to `authorization` without JavaScript.
	assert_goes_back(&done, "req-1");

	// FR-007: SSO hands the result over and redirects, without any screen
	h.request("req-2", "");
	let sso = browser.open("req-2").await;
	assert_eq!(sso.status, StatusCode::SEE_OTHER);
	assert_eq!(sso.headers[header::LOCATION], "/authorize/resume/req-2");
}

#[tokio::test]
async fn the_stylesheet_is_served_from_the_own_origin() {
	let (_, router) = app();
	let page = Browser::new(&router)
		.send(Method::GET, "/signin/style.css", &[], String::new())
		.await;
	assert_eq!(page.status, StatusCode::OK);
	assert_eq!(
		page.headers[header::CONTENT_TYPE],
		"text/css; charset=utf-8"
	);
	assert!(page.html.contains(":focus-visible"));
}

// Received values are always escaped; the password is never echoed
#[tokio::test]
async fn attacker_controlled_values_are_escaped_and_the_error_is_tied_to_the_field() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let evil = "\"><script>alert('x')</script>&@yimall.co";
	let reply = browser.login(&page, evil, "Secreta#Unica-123").await;
	assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
	reply.assert_screen();
	assert!(reply.html.contains(
		"value=\"&quot;&gt;&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;&amp;@yimall.co\""
	));
	assert!(!reply.html.contains("Secreta#Unica-123"));
	assert!(reply.html.contains("Credenciales incorrectas"));
	assert!(reply.html.contains("role=\"alert\" id=\"error\""));
	assert!(
		reply
			.html
			.contains("aria-invalid=\"true\" aria-describedby=\"error\"")
	);
}

/// Name, headers and submitted token of a refused post.
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);

// NFR-011: a form post needs its own origin and the token of the cookie
#[tokio::test]
async fn a_form_post_without_the_csrf_protection_is_refused_and_does_nothing() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let page = browser.open("req-1").await;
	let token = page.form("/login", None).hidden["csrf_token"].clone();
	let wrong = "A".repeat(43);
	let other_origin = "https://evil.example";
	let cases: &[Case<'_>] = &[
		("no origin", &[], &token),
		("foreign origin", &[("origin", other_origin)], &token),
		("null origin alone", &[("origin", "null")], &token),
		(
			"cross-site null origin",
			&[("origin", "null"), ("sec-fetch-site", "cross-site")],
			&token,
		),
		("wrong token", &[("origin", ORIGIN)], &wrong),
		("empty token", &[("origin", ORIGIN)], ""),
	];
	for path in [
		"login",
		"account",
		"cancel",
		"second-factor",
		"second-factor/email-code",
		"enrollment",
		"enrollment/totp",
		"enrollment/email-code",
	] {
		for (what, headers, submitted) in cases {
			let body = form_urlencoded::Serializer::new(String::new())
				.append_pair("csrf_token", submitted)
				.append_pair("identifier", ANA)
				.append_pair("password", ANA_PASSWORD)
				.finish();
			let mut headers = headers.to_vec();
			headers.push(("content-type", "application/x-www-form-urlencoded"));
			let reply = browser
				.send(
					Method::POST,
					&format!("/signin/requests/req-1/{path}"),
					&headers,
					body,
				)
				.await;
			assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}: {what}");
			reply.assert_screen();
		}
	}
	assert_eq!(h.identity.calls(), 0);
	assert!(delivered(&h, &id).is_empty() && !browser.has_session());

	// the allowed origin passes too
	let body = form_urlencoded::Serializer::new(String::new())
		.append_pair("csrf_token", &token)
		.append_pair("identifier", ANA)
		.append_pair("password", ANA_PASSWORD)
		.finish();
	let reply = browser
		.send(
			Method::POST,
			"/signin/requests/req-1/login",
			&[
				("origin", ORIGIN),
				("content-type", "application/x-www-form-urlencoded"),
			],
			body,
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
}

// The HTML routes take forms only; the JSON API keeps taking JSON only
#[tokio::test]
async fn a_body_that_is_not_a_form_is_refused() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	browser.open("req-1").await;
	let reply = browser
		.send(
			Method::POST,
			"/signin/requests/req-1/login",
			&[("origin", ORIGIN), ("content-type", "application/json")],
			"{}".to_owned(),
		)
		.await;
	assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
	reply.assert_screen();
}

// FR-002: an unknown request shows the error page with an identifier
#[tokio::test]
async fn an_unknown_request_shows_the_error_page() {
	let (_, router) = app();
	for request in ["req-nope", "req%20(1)"] {
		let page = Browser::new(&router).open(request).await;
		assert_eq!(page.status, StatusCode::NOT_FOUND);
		page.assert_screen();
		assert!(page.html.contains("Identificador: <code>"));
		assert!(page.forms().is_empty());
	}
}

// US-004: TOTP, a refused code and then the right one
#[tokio::test]
async fn the_totp_second_factor_works_with_plain_forms() {
	let (h, router) = app();
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let factors = browser.login(&page, ANA, ANA_PASSWORD).await;
	factors.assert_screen();
	assert!(!browser.has_session());
	assert!(!factors.has_form("/email-code"), "only enrolled factors");
	let wrong = browser
		.submit(
			&factors.form("/second-factor", Some("totp")),
			&[("code", "000000")],
		)
		.await;
	assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
	wrong.assert_screen();
	assert!(wrong.html.contains("El código no es válido."));
	assert!(wrong.html.contains("aria-invalid=\"true\""));
	let done = browser
		.submit(
			&wrong.form("/second-factor", Some("totp")),
			&[("code", TOTP_CODE)],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert!(browser.has_session());
	assert!(!browser.cookies.contains_key("__Host-idp_login"));
}

// US-004: email code and backup code
#[tokio::test]
async fn the_email_and_backup_codes_work_with_plain_forms() {
	let (h, router) = app();
	h.identity.set_factors(ANA, &[FactorKind::Email]);
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let factors = browser.login(&page, ANA, ANA_PASSWORD).await;
	let sent = browser
		.submit(&factors.form("/second-factor/email-code", None), &[])
		.await;
	assert_eq!(sent.status, StatusCode::OK);
	let code = mailed_code(&h).await;
	assert!(!sent.html.contains(&code));
	let done = browser
		.submit(
			&sent.form("/second-factor", Some("email")),
			&[("code", &code)],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert!(browser.has_session());

	h.identity.set_factors(LUIS, &[FactorKind::Totp]);
	h.identity.set_backup_codes(LUIS, &["respaldo-1"]);
	let mut other = Browser::new(&router);
	h.request("req-2", "");
	let page = other.open("req-2").await;
	let factors = other.login(&page, LUIS, LUIS_PASSWORD).await;
	let done = other
		.submit(
			&factors.form("/second-factor", Some("backup_code")),
			&[("code", "respaldo-1")],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert!(other.has_session());
}

// FR-032, FR-039: send failures and the limit of codes
#[tokio::test]
async fn a_code_that_cannot_be_sent_or_the_send_limit_are_explained() {
	let (h, router) = app();
	h.identity.set_factors(ANA, &[FactorKind::Email]);
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let mut factors = browser.login(&page, ANA, ANA_PASSWORD).await;
	h.fail_mail.store(true, std::sync::atomic::Ordering::SeqCst);
	let failed = browser
		.submit(&factors.form("/second-factor/email-code", None), &[])
		.await;
	assert_eq!(failed.status, StatusCode::BAD_GATEWAY);
	assert!(failed.html.contains("No pudimos enviar el código"));
	h.fail_mail
		.store(false, std::sync::atomic::Ordering::SeqCst);
	for _ in 0..3 {
		factors = browser
			.submit(&factors.form("/second-factor/email-code", None), &[])
			.await;
	}
	assert_eq!(factors.status, StatusCode::TOO_MANY_REQUESTS);
	factors.assert_screen();
	assert!(factors.headers.contains_key(header::RETRY_AFTER));
	assert!(factors.html.contains("Podrás pedir otro en"));
}

// US-005: TOTP enrollment with QR, then the backup codes, shown once
#[tokio::test]
async fn the_totp_enrollment_shows_the_qr_and_key_and_then_the_backup_codes() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = h.request_with("req-1", |request| {
		request.acr_values = vec![identity_provider::authentication::domain::Acr::Mfa];
	});
	let page = browser.open("req-1").await;
	let choice = browser.login(&page, ANA, ANA_PASSWORD).await;
	choice.assert_screen();
	let secret = browser
		.submit(&choice.form("/enrollment/totp", None), &[])
		.await;
	secret.assert_screen();
	assert!(secret.html.contains("<svg class=\"qr\""));
	assert!(secret.html.contains("JBSWY3DPEHPK3PXP"));
	assert!(!secret.html.contains("otpauth://"));
	let form = secret.form("/enrollment", Some("totp"));
	assert!(
		!form.html.contains("JBSWY3DPEHPK3PXP"),
		"no secret posted back"
	);
	let wrong = browser.submit(&form, &[("code", "000000")]).await;
	assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
	assert!(!wrong.html.contains("JBSWY3DPEHPK3PXP"), "shown once");
	let done = browser
		.submit(
			&wrong.form("/enrollment", Some("totp")),
			&[("code", ENROLL_CODE)],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	done.assert_screen();
	assert_eq!(done.html.matches("<li>").count(), 10);
	assert!(done.html.contains("No volverán a mostrarse"));
	assert!(browser.has_session());
	assert!(matches!(
		delivered(&h, &id).as_slice(),
		[AuthenticationOutcome::Authenticated(_)]
	));
}

#[tokio::test]
async fn the_email_enrollment_works_with_plain_forms() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request_with("req-1", |request| {
		request.acr_values = vec![identity_provider::authentication::domain::Acr::Mfa];
	});
	let page = browser.open("req-1").await;
	let choice = browser.login(&page, ANA, ANA_PASSWORD).await;
	let sent = browser
		.submit(&choice.form("/enrollment/email-code", None), &[])
		.await;
	sent.assert_screen();
	let code = mailed_code(&h).await;
	let done = browser
		.submit(&sent.form("/enrollment", Some("email")), &[("code", &code)])
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert!(done.html.contains("códigos de respaldo"));
	assert!(browser.has_session());
}

// FR-010 to FR-013
#[tokio::test]
async fn the_account_selection_works_with_plain_forms() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	for (request, identifier, password) in
		[("req-1", ANA, ANA_PASSWORD), ("req-2", LUIS, LUIS_PASSWORD)]
	{
		h.request(request, "login");
		let page = browser.open(request).await;
		browser.login(&page, identifier, password).await;
	}
	let id = h.request("req-3", "");
	let selection = browser.open("req-3").await;
	selection.assert_screen();
	assert!(selection.html.contains(ANA) && selection.html.contains(LUIS));
	let form = selection.form("/account", None);
	let other = browser.submit(&form, &[("other", "true")]).await;
	assert!(other.has_form("/login"));
	assert!(other.html.contains("name=\"identifier\" value=\"\""));
	let chosen = form
		.html
		.split("name=\"sub\" value=\"")
		.nth(1)
		.and_then(|rest| rest.split('"').next())
		.unwrap()
		.to_owned();
	let done = browser.submit(&form, &[("sub", &chosen)]).await;
	assert_eq!(done.status, StatusCode::OK);
	assert!(done.forms().is_empty());
	assert_eq!(delivered(&h, &id).len(), 1);
}

// FR-004: cancel from every screen of the flow
#[tokio::test]
async fn every_screen_of_the_flow_can_cancel() {
	let cancelled = AuthenticationOutcome::NoUser(NoUserResult::Cancelled);
	let (h, router) = app();

	// login
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let page = browser.open("req-1").await;
	let done = browser.cancel(&page).await;
	done.assert_screen();
	assert_eq!(delivered(&h, &id), vec![cancelled.clone()]);

	// second factor
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let id = h.request("req-2", "");
	let page = browser.open("req-2").await;
	let factors = browser.login(&page, ANA, ANA_PASSWORD).await;
	browser.cancel(&factors).await;
	assert_eq!(delivered(&h, &id), vec![cancelled.clone()]);
	assert!(!browser.cookies.contains_key("__Host-idp_login"));

	// enrollment
	let id = h.request_with("req-3", |request| {
		request.acr_values = vec![identity_provider::authentication::domain::Acr::Mfa];
	});
	let page = browser.open("req-3").await;
	let choice = browser.login(&page, LUIS, LUIS_PASSWORD).await;
	browser.cancel(&choice).await;
	assert_eq!(delivered(&h, &id), vec![cancelled]);
	assert!(!browser.has_session());
}

// A step without its pending login starts again
#[tokio::test]
async fn a_lost_pending_login_asks_to_start_again() {
	let (h, router) = app();
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let factors = browser.login(&page, ANA, ANA_PASSWORD).await;
	browser.cookies.remove("__Host-idp_login");
	let reply = browser
		.submit(
			&factors.form("/second-factor", Some("totp")),
			&[("code", TOTP_CODE)],
		)
		.await;
	assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
	reply.assert_screen();
	assert!(
		reply
			.html
			.contains("<a href=\"/signin/requests/req-1\">Volver a empezar</a>")
	);
}

// FR-071: the lockout screen
#[tokio::test]
async fn the_tenth_failure_shows_the_block_screen_with_retry_after() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let mut page = browser.open("req-1").await;
	for _ in 0..10 {
		page = browser.login(&page, ANA, "mala").await;
		assert_eq!(page.status, StatusCode::UNAUTHORIZED);
	}
	let blocked = browser.login(&page, ANA, ANA_PASSWORD).await;
	assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
	blocked.assert_screen();
	assert_eq!(blocked.headers[header::RETRY_AFTER], "300");
	assert!(blocked.html.contains("en 5 minutos"));
	assert!(!blocked.has_form("/login") && blocked.has_form("/cancel"));
}

// FR-050: the sixth account must close one of the five sessions
#[tokio::test]
async fn the_sixth_account_chooses_a_session_to_close() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	for n in 1..=5 {
		let email = format!("u{n}@yimall.co");
		h.identity
			.add(&email, "Clave#2026", harness::FakeState::Active, false);
		let request = format!("req-{n}");
		h.request(&request, "login");
		let mut page = browser.open(&request).await;
		// with several sessions the selection comes first (FR-011)
		if page.has_form("/account") {
			let form = page.form("/account", None);
			page = browser.submit(&form, &[("other", "true")]).await;
		}
		assert_eq!(
			browser.login(&page, &email, "Clave#2026").await.status,
			StatusCode::OK
		);
		h.advance(1);
	}
	h.request("req-6", "login");
	let selection = browser.open("req-6").await;
	let form = selection.form("/account", None);
	let page = browser.submit(&form, &[("other", "true")]).await;
	let limit = browser.login(&page, ANA, ANA_PASSWORD).await;
	assert_eq!(limit.status, StatusCode::CONFLICT);
	limit.assert_screen();
	assert_eq!(limit.html.matches("name=\"close_session\"").count(), 5);
	let form = limit.form("/login", None);
	let sid = form
		.html
		.split("name=\"close_session\" value=\"")
		.nth(1)
		.and_then(|rest| rest.split('"').next())
		.unwrap()
		.to_owned();
	let done = browser
		.submit(
			&form,
			&[
				("identifier", ANA),
				("password", ANA_PASSWORD),
				("close_session", &sid),
			],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
}

// FR-107: what the guard of the wiring refuses shows the block screen; what
// the guard does not cover is not touched
#[tokio::test]
async fn a_refusal_of_the_guard_shows_the_block_screen() {
	let h = FlowHarness::new(MemoryBackend::new().stores());
	let router = build_router_guarding_sign_in(state(&h), |route| {
		route.layer(middleware::from_fn(
			|request: AxumRequest, next: Next| async {
				if request.method() == Method::POST {
					return (
						StatusCode::TOO_MANY_REQUESTS,
						[(header::RETRY_AFTER, "2400")],
						"{}",
					)
						.into_response();
				}
				next.run(request).await
			},
		))
	});
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let page = browser.open("req-1").await;
	for path in [
		"login",
		"second-factor",
		"second-factor/email-code",
		"enrollment",
		"enrollment/totp",
		"enrollment/email-code",
		"recovery",
		"recovery/code",
		"recovery/second-factor",
		"recovery/second-factor/email-code",
		"recovery/password",
	] {
		let reply = browser
			.send(
				Method::POST,
				&format!("/signin/requests/req-1/{path}"),
				&[],
				String::new(),
			)
			.await;
		assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS, "{path}");
		reply.assert_screen();
		assert_eq!(reply.headers[header::RETRY_AFTER], "2400");
		assert!(reply.html.contains("en 40 minutos"), "{}", reply.html);
	}
	assert_eq!(h.identity.calls(), 0);
	let done = browser.cancel(&page).await;
	assert_eq!(done.status, StatusCode::OK);
	assert_eq!(delivered(&h, &id).len(), 1);
}

// The JSON API keeps its strict `Origin` check
#[tokio::test]
async fn the_json_api_does_not_accept_a_null_origin() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let token = page.form("/login", None).hidden["csrf_token"].clone();
	let reply = browser
		.send(
			Method::POST,
			"/authn/requests/req-1/cancel",
			&[
				("origin", "null"),
				("sec-fetch-site", "same-origin"),
				("x-csrf-token", &token),
			],
			String::new(),
		)
		.await;
	assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

// --- entry decisions not covered above ---

// FR-092: a `pwd` session of a user with a factor only needs the factor
#[tokio::test]
async fn a_session_steps_up_with_only_the_second_factor() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	browser.login(&page, ANA, ANA_PASSWORD).await;
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	let id = h.request_with("req-2", |request| {
		request.acr_values = vec![identity_provider::authentication::domain::Acr::Mfa];
	});
	let factors = browser.open("req-2").await;
	factors.assert_screen();
	assert!(!factors.has_form("/login"), "no password again");
	let done = browser
		.submit(
			&factors.form("/second-factor", Some("totp")),
			&[("code", TOTP_CODE)],
		)
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert_eq!(delivered(&h, &id).len(), 1);
}

// FR-094, FR-018
#[tokio::test]
async fn prompt_create_and_prompt_none_show_no_sign_in_form() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "create");
	let create = browser.open("req-1").await;
	create.assert_screen();
	assert!(!create.has_form("/login") && create.has_form("/cancel"));
	assert!(create.html.contains("todavía no está disponible"));

	let id = h.request("req-2", "none");
	let none = browser.open("req-2").await;
	assert_eq!(none.status, StatusCode::SEE_OTHER);
	assert_eq!(none.headers[header::LOCATION], "/authorize/resume/req-2");
	assert_eq!(
		delivered(&h, &id),
		vec![AuthenticationOutcome::NoUser(NoUserResult::LoginRequired)]
	);
}

// FR-025, FR-089
#[tokio::test]
async fn a_disabled_account_or_identity_down_does_not_authenticate() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	h.identity.set_state(ANA, FakeState::Inactive);
	let disabled = browser.login(&page, ANA, ANA_PASSWORD).await;
	assert_eq!(disabled.status, StatusCode::FORBIDDEN);
	disabled.assert_screen();
	assert!(disabled.html.contains("La cuenta está desactivada."));
	h.identity.set_down(true);
	let down = browser.login(&disabled, ANA, ANA_PASSWORD).await;
	assert_eq!(down.status, StatusCode::SERVICE_UNAVAILABLE);
	down.assert_screen();
	assert!(down.html.contains("Identificador: <code>"));
	assert!(!browser.has_session());
}

// --- password recovery (US-009) ---

const NEW_PASSWORD: &str = "Camion#2027";

impl Browser<'_> {
	async fn follow(&mut self, page: &Page, href: &str) -> Page {
		assert!(
			page.html.contains(&format!("href=\"{href}\"")),
			"no link {href} in {}",
			page.html
		);
		self.send(Method::GET, href, &[], String::new()).await
	}

	/// From the login of `request` to the screen that asks for the code.
	async fn ask_recovery(&mut self, request: &str, who: &str) -> Page {
		let login = self.open(request).await;
		let start = self
			.follow(&login, &format!("/signin/requests/{request}/recovery"))
			.await;
		assert_eq!(start.status, StatusCode::OK, "{}", start.html);
		start.assert_screen();
		self.submit(&start.form("/recovery", None), &[("identifier", who)])
			.await
	}

	async fn send_recovery_code(&mut self, page: &Page, code: &str) -> Page {
		let form = page.form("/recovery/code", None);
		self.submit(&form, &[("code", code)]).await
	}

	async fn new_password(&mut self, page: &Page, password: &str) -> Page {
		let form = page.form("/recovery/password", None);
		self.submit(&form, &[("password", password)]).await
	}
}

// FR-022, FR-059, BR-012: the same screen for every identifier
#[tokio::test]
async fn the_recovery_request_screen_is_the_same_for_every_identifier() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let mut pages = Vec::new();
	for who in [ANA, "nadie@yimall.co"] {
		let page = browser.ask_recovery("req-1", who).await;
		assert_eq!(page.status, StatusCode::OK);
		page.assert_screen();
		assert!(page.html.contains("Si la cuenta existe y está activa"));
		assert!(!browser.cookies.contains_key("__Host-idp_recovery"));
		pages.push(page.html.replace(who, "?"));
	}
	assert_eq!(pages[0], pages[1]);
	h.recovery.finish_deliveries().await;
	assert_eq!(h.mail.sent().len(), 1);
}

// FR-059, FR-061 to FR-068: code, policy, leaked, new session
#[tokio::test]
async fn the_recovery_works_with_plain_forms() {
	let (h, router) = app();
	h.probe.leak("Password1!");
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let sent = browser.ask_recovery("req-1", ANA).await;
	let code = mailed_code(&h).await;
	let wrong = if code == "000000" { "000001" } else { "000000" };
	let refused = browser.send_recovery_code(&sent, wrong).await;
	assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
	refused.assert_screen();
	assert!(refused.html.contains("El código no es válido."));

	let ask = browser.send_recovery_code(&refused, &code).await;
	assert_eq!(ask.status, StatusCode::OK, "{}", ask.html);
	ask.assert_screen();
	assert!(ask.html.contains("De 8 a 64 caracteres"));
	assert!(browser.cookies.contains_key("__Host-idp_recovery"));

	let weak = browser.new_password(&ask, "abc").await;
	assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
	weak.assert_screen();
	for rule in [
		"Falta: de 8 a 64 caracteres",
		"Falta: una mayúscula",
		"Falta: un número",
		"Falta: un símbolo",
	] {
		assert!(weak.html.contains(rule), "{rule}: {}", weak.html);
	}
	assert!(!weak.html.contains("Falta: una minúscula"));
	assert!(!weak.html.contains("value=\"abc\""));

	let leaked = browser.new_password(&weak, "Password1!").await;
	assert_eq!(leaked.status, StatusCode::UNPROCESSABLE_ENTITY);
	assert!(leaked.html.contains("filtraciones"));
	assert!(!leaked.html.contains("Password1!"));

	let done = browser.new_password(&leaked, NEW_PASSWORD).await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	done.assert_screen();
	assert!(done.html.contains("Tu contraseña se cambió"));
	assert!(!done.html.contains(NEW_PASSWORD));
	assert!(browser.has_session());
	assert!(!browser.cookies.contains_key("__Host-idp_recovery"));
	assert_eq!(h.identity.password_of(ANA), NEW_PASSWORD);
	assert_eq!(delivered(&h, &id).len(), 1);
}

// FR-060, FR-091: the second factor, including the email code
#[tokio::test]
async fn the_recovery_asks_for_the_second_factor() {
	let (h, router) = app();
	h.identity
		.set_factors(ANA, &[FactorKind::Totp, FactorKind::Email]);
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let sent = browser.ask_recovery("req-1", ANA).await;
	let factors = browser
		.send_recovery_code(&sent, &mailed_code(&h).await)
		.await;
	assert_eq!(factors.status, StatusCode::OK, "{}", factors.html);
	factors.assert_screen();
	assert!(!factors.has_form("/recovery/password"));
	let wrong = browser
		.submit(
			&factors.form("/recovery/second-factor", Some("totp")),
			&[("code", "000000")],
		)
		.await;
	assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
	wrong.assert_screen();
	assert!(wrong.html.contains("El código no es válido."));
	let mailed = browser
		.submit(&wrong.form("/recovery/second-factor/email-code", None), &[])
		.await;
	assert_eq!(mailed.status, StatusCode::OK, "{}", mailed.html);
	let ask = browser
		.submit(
			&mailed.form("/recovery/second-factor", Some("email")),
			&[("code", &mailed_code(&h).await)],
		)
		.await;
	assert_eq!(ask.status, StatusCode::OK, "{}", ask.html);
	assert!(ask.has_form("/recovery/password"));
}

// A recovery without its cookie starts again; cancel is always there
#[tokio::test]
async fn a_lost_recovery_starts_again_and_every_step_can_cancel() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let sent = browser.ask_recovery("req-1", ANA).await;
	assert!(sent.has_form("/cancel"));
	let ask = browser
		.send_recovery_code(&sent, &mailed_code(&h).await)
		.await;
	let handle = browser.cookies.remove("__Host-idp_recovery").unwrap();
	let lost = browser.new_password(&ask, NEW_PASSWORD).await;
	assert_eq!(lost.status, StatusCode::UNAUTHORIZED);
	lost.assert_screen();
	assert!(
		lost.html
			.contains("href=\"/signin/requests/req-1/recovery\"")
	);
	assert_eq!(h.identity.password_of(ANA), ANA_PASSWORD);

	browser
		.cookies
		.insert("__Host-idp_recovery".to_owned(), handle);
	let done = browser.cancel(&ask).await;
	done.assert_screen();
	assert!(!browser.cookies.contains_key("__Host-idp_recovery"));
	assert_eq!(
		delivered(&h, &id),
		vec![AuthenticationOutcome::NoUser(NoUserResult::Cancelled)]
	);
}

// FR-069: the request expired meanwhile; FR-071: the pair is blocked
#[tokio::test]
async fn the_recovery_end_without_its_request_and_the_block_have_screens() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = h.request("req-1", "");
	let sent = browser.ask_recovery("req-1", ANA).await;
	h.advance(590);
	let ask = browser
		.send_recovery_code(&sent, &mailed_code(&h).await)
		.await;
	h.advance(30);
	let done = browser.new_password(&ask, NEW_PASSWORD).await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert!(done.html.contains("Vuelve a la aplicación"));
	assert!(browser.has_session());
	assert!(delivered(&h, &id).is_empty());

	let mut other = Browser::new(&router);
	h.request("req-2", "");
	let mut page = other.ask_recovery("req-2", LUIS).await;
	for _ in 0..10 {
		page = other.send_recovery_code(&page, "no-es").await;
		assert_eq!(page.status, StatusCode::UNAUTHORIZED);
	}
	let blocked = other.send_recovery_code(&page, "no-es").await;
	assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
	blocked.assert_screen();
	assert_eq!(blocked.headers[header::RETRY_AFTER], "300");
}

// FR-002: an unknown request is only told on the post
#[tokio::test]
async fn an_unknown_request_in_the_recovery_is_an_error_page() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	browser.open("req-1").await;
	let start = browser
		.send(
			Method::GET,
			"/signin/requests/req-gone/recovery",
			&[],
			String::new(),
		)
		.await;
	let reply = browser
		.submit(&start.form("/recovery", None), &[("identifier", ANA)])
		.await;
	assert_eq!(reply.status, StatusCode::NOT_FOUND);
	reply.assert_screen();
	assert!(reply.html.contains("Identificador: <code>"));
	assert!(h.mail.sent().is_empty());
}

// NFR-011: the recovery and logout posts need the CSRF protection
#[tokio::test]
async fn recovery_and_logout_posts_without_csrf_are_refused() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	h.request("req-1", "");
	let page = browser.open("req-1").await;
	let token = page.form("/login", None).hidden["csrf_token"].clone();
	for path in [
		"/signin/requests/req-1/recovery",
		"/signin/requests/req-1/recovery/code",
		"/signin/requests/req-1/recovery/second-factor",
		"/signin/requests/req-1/recovery/second-factor/email-code",
		"/signin/requests/req-1/recovery/password",
		"/signin/logout/confirm",
		"/signin/logout/reject",
	] {
		for (headers, submitted) in [
			(&[("origin", "https://evil.example")][..], token.as_str()),
			(&[("origin", ORIGIN)][..], ""),
		] {
			let body = form_urlencoded::Serializer::new(String::new())
				.append_pair("csrf_token", submitted)
				.append_pair("identifier", ANA)
				.finish();
			let mut headers = headers.to_vec();
			headers.push(("content-type", "application/x-www-form-urlencoded"));
			let reply = browser.send(Method::POST, path, &headers, body).await;
			assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
			reply.assert_screen();
		}
	}
	assert!(h.mail.sent().is_empty());
}

// --- logout (US-007) ---

impl Browser<'_> {
	async fn sign_in(&mut self, h: &FlowHarness, request: &str, who: &str, password: &str) {
		h.request(request, "login");
		let mut page = self.open(request).await;
		if page.has_form("/account") {
			let form = page.form("/account", None);
			page = self.submit(&form, &[("other", "true")]).await;
		}
		let done = self.login(&page, who, password).await;
		assert_eq!(done.status, StatusCode::OK, "{}", done.html);
		h.advance(1);
	}

	async fn logout(&mut self, query: &str) -> Page {
		self.send(
			Method::GET,
			&format!("/signin/logout{query}"),
			&[],
			String::new(),
		)
		.await
	}

	fn sessions(&self) -> usize {
		self.cookies
			.keys()
			.filter(|name| name.starts_with("__Host-idp_session_"))
			.count()
	}
}

fn first_sid(form: &Form) -> String {
	form.html
		.split("name=\"sid\" value=\"")
		.nth(1)
		.and_then(|rest| rest.split('"').next())
		.expect("a sid")
		.to_owned()
}

// FR-054, FR-056, FR-057: confirm or reject
#[tokio::test]
async fn the_logout_is_confirmed_or_rejected_with_plain_forms() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	browser.sign_in(&h, "req-1", ANA, ANA_PASSWORD).await;
	let confirm = browser.logout("").await;
	assert_eq!(confirm.status, StatusCode::OK);
	confirm.assert_screen();
	assert!(confirm.html.contains("¿Cerrar sesión?") && confirm.html.contains(ANA));
	let kept = browser
		.submit(&confirm.form("/logout/reject", None), &[])
		.await;
	kept.assert_screen();
	assert!(kept.html.contains("Tu sesión sigue abierta"));
	assert_eq!(browser.sessions(), 1);

	let form = confirm.form("/logout/confirm", None);
	let done = browser.submit(&form, &[]).await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	done.assert_screen();
	assert!(done.html.contains("Sesión cerrada"));
	assert_eq!(browser.sessions(), 0);
	let again = browser.submit(&form, &[]).await;
	assert_eq!(again.status, StatusCode::BAD_REQUEST);
	again.assert_screen();
	let none = browser.logout("").await;
	none.assert_screen();
	assert!(none.html.contains("No hay ninguna sesión abierta"));
	assert!(none.forms().is_empty());
}

// FR-055, BR-015: with several sessions and no hint the user chooses
#[tokio::test]
async fn the_logout_asks_which_session_and_closes_only_that_one() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	browser.sign_in(&h, "req-1", ANA, ANA_PASSWORD).await;
	browser.sign_in(&h, "req-2", LUIS, LUIS_PASSWORD).await;
	let select = browser.logout("").await;
	select.assert_screen();
	assert!(select.html.contains(ANA) && select.html.contains(LUIS));
	let form = select.form("/logout/confirm", None);
	let sid = first_sid(&form);
	let done = browser.submit(&form, &[("sid", &sid)]).await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	assert_eq!(browser.sessions(), 1);

	// a hint names the session
	browser.sign_in(&h, "req-3", ANA, ANA_PASSWORD).await;
	let hinted = browser.logout("?logout_hint=luis%40yimall.co").await;
	assert!(hinted.html.contains(LUIS) && !hinted.html.contains(ANA));
	let bad = browser.logout("?sid=%3Cx%3E").await;
	assert_eq!(bad.status, StatusCode::BAD_REQUEST);
	bad.assert_screen();
	assert_eq!(browser.sessions(), 2);
}

// A logout asked by `authorization` (RP-initiated logout, decision D-07)
#[tokio::test]
async fn a_requested_logout_is_confirmed_and_handed_back() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	browser.sign_in(&h, "req-1", ANA, ANA_PASSWORD).await;
	browser.sign_in(&h, "req-2", LUIS, LUIS_PASSWORD).await;
	let id = PendingRequestId::parse("out-1").unwrap();
	h.authorization.add_logout(
		&id,
		RequestedLogout {
			sub: None,
			logout_hint: Some(LUIS.to_owned()),
		},
	);
	let confirm = browser.logout("?request=out-1").await;
	confirm.assert_screen();
	// The hint of the request names the session (FR-056).
	assert!(confirm.html.contains(LUIS) && !confirm.html.contains(ANA));
	let done = browser
		.submit(&confirm.form("/logout/confirm", None), &[])
		.await;
	assert_eq!(done.status, StatusCode::OK, "{}", done.html);
	done.assert_screen();
	assert!(done.html.contains("Sesión cerrada"));
	let location = "/logout/resume/out-1";
	let refresh = format!("<meta http-equiv=\"refresh\" content=\"0; url={location}\">");
	assert!(done.html.contains(&refresh), "{}", done.html);
	assert!(h.authorization.logout_reported(&id));
	assert_eq!(browser.sessions(), 1);
}

#[tokio::test]
async fn a_requested_logout_with_nothing_to_close_goes_back_at_once() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	let id = PendingRequestId::parse("out-2").unwrap();
	h.authorization.add_logout(
		&id,
		RequestedLogout {
			sub: None,
			logout_hint: None,
		},
	);
	let page = browser.logout("?request=out-2").await;
	assert_eq!(page.status, StatusCode::SEE_OTHER, "{}", page.html);
	assert_eq!(page.headers[header::LOCATION], "/logout/resume/out-2");
	assert!(h.authorization.logout_reported(&id));
	let unknown = browser.logout("?request=nope").await;
	assert_eq!(unknown.status, StatusCode::NOT_FOUND);
	unknown.assert_screen();
}

// A rejected logout is not reported (FR-057)
#[tokio::test]
async fn a_rejected_requested_logout_stays() {
	let (h, router) = app();
	let mut browser = Browser::new(&router);
	browser.sign_in(&h, "req-1", ANA, ANA_PASSWORD).await;
	let id = PendingRequestId::parse("out-3").unwrap();
	h.authorization.add_logout(
		&id,
		RequestedLogout {
			sub: None,
			logout_hint: None,
		},
	);
	let confirm = browser.logout("?request=out-3").await;
	let kept = browser
		.submit(&confirm.form("/logout/reject", None), &[])
		.await;
	assert!(kept.html.contains("Tu sesión sigue abierta"));
	assert!(!h.authorization.logout_reported(&id));
	assert_eq!(browser.sessions(), 1);
}
