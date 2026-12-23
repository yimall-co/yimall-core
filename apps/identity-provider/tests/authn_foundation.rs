//! Foundation of `authentication` (T-01): the HTTP router layers (common
//! security headers FR-109 and `no-store`), the adapters facade and the
//! context-wide guarantees that need no database.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use identity_provider::authentication::application::ports::{
	AdminAuthError, CodePurpose, EmailContent, EmailMessage, EmailSender, PasswordChange,
	RecoveryLookup,
};
use identity_provider::authentication::domain::{
	Acr, BrowserId, EmailAddress, NewSession, RequestContext, SecretText, Session, SessionCookie,
	SessionId, SessionSlot, Subject,
};
use identity_provider::authentication::infrastructure::AuthenticationAdapters;
use identity_provider::authentication::infrastructure::memory::ManualClock;
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router,
};
use identity_provider::shared_kernel::Timestamp;
use tower::ServiceExt;

const T0: i64 = 1_797_242_400;
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";

fn router() -> axum::Router {
	let adapters = AuthenticationAdapters::in_memory();
	let origin = AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap();
	build_router(AuthnHttpState::new(
		adapters.login_flow(),
		adapters.second_factor_flow(),
		origin,
	))
}

async fn call(method: Method, uri: &str) -> (StatusCode, axum::http::HeaderMap) {
	let response = router()
		.oneshot(
			Request::builder()
				.method(method)
				.uri(uri)
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	(response.status(), response.headers().clone())
}

fn header_text(headers: &axum::http::HeaderMap, name: header::HeaderName) -> &str {
	headers
		.get(name)
		.and_then(|v| v.to_str().ok())
		.unwrap_or("")
}

// FR-109, BR-036: every response, also the 404 ones, carries the headers
#[tokio::test]
async fn every_response_carries_the_common_security_headers_and_no_store() {
	for (method, uri) in [
		(Method::GET, "/"),
		(Method::POST, "/authn/login"),
		(Method::GET, "/authn/anything/else"),
		(Method::DELETE, "/"),
	] {
		let (status, headers) = call(method, uri).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
		assert_security_headers(&headers);
	}
}

// FR-109 also holds for a routing error of a real route (405)
#[tokio::test]
async fn a_method_not_allowed_response_carries_the_headers_too() {
	let (status, headers) = call(Method::GET, "/authn/requests/req-1/login").await;
	assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
	assert_security_headers(&headers);
}

fn assert_security_headers(headers: &axum::http::HeaderMap) {
	{
		assert_eq!(
			header_text(headers, header::STRICT_TRANSPORT_SECURITY),
			"max-age=31536000; includeSubDomains"
		);
		assert_eq!(
			header_text(headers, header::X_CONTENT_TYPE_OPTIONS),
			"nosniff"
		);
		assert_eq!(header_text(headers, header::REFERRER_POLICY), "no-referrer");
		assert_eq!(
			header_text(headers, header::CONTENT_SECURITY_POLICY),
			"frame-ancestors 'none'"
		);
		assert_eq!(header_text(headers, header::CACHE_CONTROL), "no-store");
	}
}

// The in-memory facade is usable end to end: a transaction, a read, a clock
#[tokio::test]
async fn the_in_memory_adapters_store_a_session_and_serve_it_to_the_queries() {
	let clock = std::sync::Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
	let adapters = AuthenticationAdapters::in_memory().with_clock(clock.clone());
	let cookie = SessionCookie::generate().unwrap();
	let session = Session::create(
		NewSession {
			sid: SessionId::generate().unwrap(),
			cookie_hash: cookie.hash(),
			sub: Subject::restore(SUB).unwrap(),
			acr: Acr::Pwd,
			browser: BrowserId::generate().unwrap().hash(),
			slot: SessionSlot::new(0).unwrap(),
			remember: false,
			context: RequestContext::none(),
		},
		adapters.clock.now(),
	);
	let mut tx = adapters.unit_of_work.begin().await.unwrap();
	tx.sessions().save(&session).await.unwrap();
	tx.commit().await.unwrap();

	let found = adapters
		.session_queries
		.find_valid_by_cookie(&cookie.hash(), adapters.clock.now())
		.await
		.unwrap();
	assert_eq!(found.map(|v| v.sid), Some(session.sid().clone()));
	clock.advance_secs(31 * 60);
	assert!(
		adapters
			.session_queries
			.find_valid_by_cookie(&cookie.hash(), adapters.clock.now())
			.await
			.unwrap()
			.is_none()
	);
}

// Unconfigured read side fails closed instead of answering "no sessions"
#[tokio::test]
async fn a_storage_without_configured_queries_fails_closed() {
	let store = identity_provider::authentication::infrastructure::memory::InMemoryStore::new();
	let adapters = AuthenticationAdapters::with_unit_of_work(std::sync::Arc::new(store));
	let error = adapters
		.session_queries
		.find_valid_by_cookie(
			&SessionCookie::generate().unwrap().hash(),
			Timestamp::from_epoch_secs(T0),
		)
		.await
		.expect_err("must fail closed");
	assert!(matches!(
		error,
		identity_provider::shared_kernel::DomainError::Unavailable { .. }
	));
}

// FR-089: the recovery ports towards `identity-and-accounts` are closed until
// the ACL is configured; they answer `Unavailable`, never «not recoverable»
#[tokio::test]
async fn the_recovery_ports_fail_closed_until_the_acl_is_configured() {
	let adapters = AuthenticationAdapters::in_memory();
	assert_eq!(
		adapters.recovery_directory.find("ana@yimall.co").await,
		RecoveryLookup::Unavailable
	);
	assert_eq!(
		adapters
			.password_setter
			.set(
				&Subject::restore(SUB).unwrap(),
				&SecretText::new("Nueva.Ruta2027"),
				&RequestContext::none(),
			)
			.await,
		PasswordChange::Unavailable
	);
}

// The administrator API is closed until a token is configured
#[tokio::test]
async fn the_administrator_authenticator_is_closed_by_default_and_opens_with_a_token() {
	let closed = AuthenticationAdapters::in_memory();
	assert_eq!(
		closed
			.admin_authenticator
			.authenticate(Some("Bearer anything"))
			.await,
		Err(AdminAuthError::Unauthenticated)
	);
	let open = AuthenticationAdapters::in_memory().with_admin_token(Some("a-static-admin-token"));
	assert!(
		open.admin_authenticator
			.authenticate(Some("Bearer a-static-admin-token"))
			.await
			.is_ok()
	);
}

// NFR-007: the dev email sender keeps the code only in its buffer
#[tokio::test]
async fn the_dev_email_sender_never_exposes_a_code_through_debug() {
	let sender = identity_provider::authentication::infrastructure::DevEmailSender::new();
	let message = EmailMessage {
		recipient: EmailAddress::parse("ana@yimall.co").unwrap(),
		content: EmailContent::OneTimeCode {
			purpose: CodePurpose::Recovery,
			code: SecretText::new("118204"),
		},
	};
	sender.send(message).await.unwrap();
	let sent = sender.sent();
	assert_eq!(sent.len(), 1);
	let shown = format!("{sent:?}");
	assert!(!shown.contains("118204"), "{shown}");
	assert!(!shown.contains("ana@yimall.co"), "{shown}");
}
