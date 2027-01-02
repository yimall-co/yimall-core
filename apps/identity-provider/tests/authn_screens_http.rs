//! The screens of the sign-in are of `identity-web` (BR-021, ADR-006): this
//! context answers its JSON API only.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use backends::MemoryBackend;
use harness::FlowHarness;
use identity_provider::authentication::interface::http::{
	AllowedOrigin, AuthnHttpState, build_router,
};
use tower::ServiceExt;

#[tokio::test]
async fn the_context_serves_no_screen() {
	let h = FlowHarness::new(MemoryBackend::new().stores());
	let router = build_router(
		AuthnHttpState::new(
			h.flow.clone(),
			h.second_factor.clone(),
			AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap(),
		)
		.with_recovery(h.recovery.clone()),
	);
	for (method, uri) in [
		(Method::GET, "/signin/requests/req-1"),
		(Method::POST, "/signin/requests/req-1/login"),
		(Method::POST, "/signin/requests/req-1/second-factor"),
		(Method::POST, "/signin/requests/req-1/enrollment"),
		(Method::GET, "/signin/requests/req-1/recovery"),
		(Method::GET, "/signin/logout"),
		(Method::GET, "/signin/style.css"),
	] {
		let request = Request::builder().method(method).uri(uri);
		let response = router
			.clone()
			.oneshot(request.body(Body::empty()).unwrap())
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
	}
}
