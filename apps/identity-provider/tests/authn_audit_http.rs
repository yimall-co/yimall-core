//! HTTP surface of the audit trail query `GET /admin/authn/audit-events`
//! (US-013: FR-087, FR-088, BR-022, BR-028; decision 20): only the
//! administrator, filters `sub`, `type` and date range, pages of 100 newest
//! first, `400` for malformed filters, the query audits itself and, if it
//! cannot be audited, answers 503 without data; no secret is ever shown. In
//! memory (the use case is the same over both storages and the storage contract
//! is covered by `authn_audit_events.rs`).

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use backends::MemoryBackend;
use harness::{ANA, ANA_PASSWORD, FlowHarness};
use http_body_util::BodyExt;
use identity_provider::authentication::application::QueryAuthnAuditEvents;
use identity_provider::authentication::domain::BrowserId;
use identity_provider::authentication::infrastructure::StaticTokenAdminAuthenticator;
use identity_provider::authentication::interface::http::{
	AUDIT_EVENTS_PATH, AllowedOrigin, AuthnHttpState, build_router,
};
use serde_json::Value;
use tower::ServiceExt;

const TOKEN: &str = "token-de-administracion-0123456789";
const PEER: &str = "198.51.100.9:5000";

struct Api {
	h: FlowHarness,
	backend: MemoryBackend,
	router: Router,
}

fn api(token: Option<&str>) -> Api {
	let backend = MemoryBackend::new();
	let h = FlowHarness::new(backend.stores());
	let query = QueryAuthnAuditEvents::new(
		Arc::new(StaticTokenAdminAuthenticator::new(token)),
		Arc::clone(&h.stores.audit),
		Arc::clone(&h.stores.uow),
		h.clock.clone(),
	);
	let state = AuthnHttpState::new(
		h.flow.clone(),
		h.second_factor.clone(),
		AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap(),
	)
	.with_audit_query(query);
	Api {
		router: build_router(state),
		backend,
		h,
	}
}

async fn get(api: &Api, query: &str, auth: Option<&str>) -> (StatusCode, Option<String>, String) {
	let mut request = Request::builder().uri(format!("{AUDIT_EVENTS_PATH}{query}"));
	if let Some(auth) = auth {
		request = request.header(header::AUTHORIZATION, auth);
	}
	let mut request = request.body(Body::empty()).unwrap();
	let addr: SocketAddr = PEER.parse().unwrap();
	request.extensions_mut().insert(ConnectInfo(addr));
	let response = api.router.clone().oneshot(request).await.unwrap();
	let status = response.status();
	let challenge = response
		.headers()
		.get(header::WWW_AUTHENTICATE)
		.map(|v| v.to_str().unwrap().to_owned());
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	(
		status,
		challenge,
		String::from_utf8_lossy(&bytes).into_owned(),
	)
}

fn bearer() -> String {
	format!("Bearer {TOKEN}")
}

async fn ok(api: &Api, query: &str) -> Value {
	let (status, _, raw) = get(api, query, Some(&bearer())).await;
	assert_eq!(status, StatusCode::OK, "{raw}");
	serde_json::from_str(&raw).unwrap()
}

async fn seed(api: &Api) {
	let browser = BrowserId::generate().unwrap();
	let sid = api.h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	api.h.advance(10);
	api.h
		.flow
		.confirm_logout(&api.h.cookies(&browser), &sid)
		.await
		.unwrap();
}

// FR-088
#[tokio::test]
async fn only_the_administrator_reads_and_a_denied_query_audits_nothing() {
	let api = api(Some(TOKEN));
	seed(&api).await;
	let before = ok(&api, "").await["events"].as_array().unwrap().len();
	for auth in [None, Some("Bearer otro"), Some("Basic abc"), Some("")] {
		let (status, challenge, raw) = get(&api, "", auth).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth:?}");
		assert_eq!(challenge.as_deref(), Some("Bearer"));
		assert!(raw.contains("unauthenticated"));
		assert!(!raw.contains(TOKEN));
	}
	// the successful query above is the only one that audited itself
	let after = ok(&api, "").await["events"].as_array().unwrap().len();
	assert_eq!(after, before + 1, "only the granted query before it");
}

#[tokio::test]
async fn without_a_configured_token_nobody_enters() {
	let api = api(None);
	let (status, _, _) = get(&api, "", Some(&bearer())).await;
	assert_ne!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_route_is_closed_when_the_use_case_is_not_wired() {
	let h = FlowHarness::new(MemoryBackend::new().stores());
	let state = AuthnHttpState::new(
		h.flow.clone(),
		h.second_factor.clone(),
		AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap(),
	);
	let router = build_router(state);
	let response = router
		.oneshot(
			Request::builder()
				.uri(AUDIT_EVENTS_PATH)
				.header(header::AUTHORIZATION, bearer())
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

// FR-086, FR-087
#[tokio::test]
async fn events_come_newest_first_with_the_fields_and_filter_by_type_sub_and_range() {
	let api = api(Some(TOKEN));
	seed(&api).await;
	let all = ok(&api, "").await;
	assert_eq!(all["page"], 1);
	assert_eq!(all["page_size"], 100);
	assert_eq!(all["has_more"], false);
	let events = all["events"].as_array().unwrap();
	assert_eq!(events[0]["type"], "session_closed");
	assert_eq!(events[0]["cause"], "logout");
	assert_eq!(events[0]["sub"], api.h.sub(ANA).as_str());
	assert!(
		events[0]["occurred_at_iso"]
			.as_str()
			.unwrap()
			.ends_with('Z')
	);
	let login = ok(&api, "?type=login_succeeded").await;
	let found = login["events"].as_array().unwrap();
	assert_eq!(found.len(), 1);
	assert_eq!(found[0]["client_id"], "app-web");
	assert_eq!(found[0]["ip"], harness::IP);
	assert!(found[0]["user_agent"].is_string());
	let sub = api.h.sub(ANA);
	let by_sub = ok(&api, &format!("?sub={}", sub.as_str())).await;
	assert!(!by_sub["events"].as_array().unwrap().is_empty());
	let none = ok(&api, "?sub=7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2aff").await;
	assert!(none["events"].as_array().unwrap().is_empty());
	let past = ok(&api, "?to=2000-01-01").await;
	assert!(past["events"].as_array().unwrap().is_empty());
	let day = ok(&api, "?from=2026-12-14&to=2026-12-14").await;
	assert!(!day["events"].as_array().unwrap().is_empty());
}

// FR-088
#[tokio::test]
async fn malformed_filters_are_a_bad_request() {
	let api = api(Some(TOKEN));
	for query in [
		"?type=unknown",
		"?sub=not-a-sub",
		"?from=yesterday",
		"?to=2026-13-40",
		"?page=0",
		"?page=abc",
	] {
		let (status, _, raw) = get(&api, query, Some(&bearer())).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {raw}");
		assert!(raw.contains("invalid_request"));
	}
}

// an inverted range is not an error: nothing matches it
#[tokio::test]
async fn an_inverted_range_matches_nothing() {
	let api = api(Some(TOKEN));
	seed(&api).await;
	let inverted = ok(&api, "?from=2026-12-15&to=2026-12-01").await;
	assert!(inverted["events"].as_array().unwrap().is_empty());
}

// BR-028: 100 per page
#[tokio::test]
async fn the_second_page_holds_the_rest() {
	let api = api(Some(TOKEN));
	let browser = BrowserId::generate().unwrap();
	for n in 0..120 {
		api.h.advance(1_000);
		let request = api.h.request(&format!("req-{n}"), "");
		let _ = api
			.h
			.login(&request, "nobody@yimall.co", "x", &browser)
			.await;
	}
	let first = ok(&api, "").await;
	assert_eq!(first["events"].as_array().unwrap().len(), 100);
	assert_eq!(first["has_more"], true);
	let second = ok(&api, "?page=2").await;
	// 120 rejections plus the first query, audited
	assert_eq!(second["events"].as_array().unwrap().len(), 21);
	assert_eq!(second["has_more"], false);
}

// the query leaves its own trace and shows it afterwards
#[tokio::test]
async fn the_query_audits_itself() {
	let api = api(Some(TOKEN));
	assert!(
		ok(&api, "?type=audit_queried").await["events"]
			.as_array()
			.unwrap()
			.is_empty()
	);
	let queried = ok(&api, "?type=audit_queried").await;
	let events = queried["events"].as_array().unwrap();
	assert_eq!(events.len(), 1);
	assert_eq!(events[0]["ip"], "198.51.100.9");
}

// FR-089: no data if the query cannot be audited
#[tokio::test]
async fn a_query_that_cannot_be_audited_answers_503_without_data() {
	let api = api(Some(TOKEN));
	seed(&api).await;
	api.backend.store().fail_next_commit();
	let (status, _, raw) = get(&api, "", Some(&bearer())).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(!raw.contains("login_succeeded"), "{raw}");
}

// NFR-007
#[tokio::test]
async fn no_secret_is_ever_in_the_answer() {
	let api = api(Some(TOKEN));
	let browser = BrowserId::generate().unwrap();
	let request = api.h.request("req-s", "");
	let _ = api.h.login(&request, ANA, "Wrong#Secret99", &browser).await;
	seed(&api).await;
	let (_, _, raw) = get(&api, "", Some(&bearer())).await;
	for secret in ["Wrong#Secret99", ANA_PASSWORD, TOKEN, "password", "hash"] {
		assert!(!raw.contains(secret), "leaked {secret}");
	}
}
