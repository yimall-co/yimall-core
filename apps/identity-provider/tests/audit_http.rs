//! API de administración de `audit-and-security` (US-002) y cabeceras de
//! seguridad comunes (US-010) sobre el router propio con almacenamiento en
//! memoria: autenticación (FR-008, FR-083), filtros (FR-006, FR-007),
//! paginación y orden, y cabeceras FR-030 a FR-035.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, Response, StatusCode, header};
use axum::middleware;
use axum::routing::get;
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use identity_provider::audit_and_security::domain::{
	AdministratorId, CentralEvent, ClientId, ClientIp, EventType, NewCentralEvent, OriginContext,
	Subject,
};
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::audit_and_security::interface::http::build_router;
use identity_provider::audit_and_security::interface::http::security_headers::apply_common_headers;
use identity_provider::outbox::EventId;
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const STATIC_TOKEN: &str = "token-de-administracion-0123456789";
const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
const OTHER_SUB: &str = "11111111-2222-4333-8444-555555555555";
/// 2026-12-01T00:00:00Z.
const DEC_1: i64 = 1_796_083_200;
const DAY: i64 = 86_400;

/// Autenticador guionado por el valor del token: `admin`, `forbidden`,
/// `mfa`, `down`; todo lo demás, sin autenticar.
struct ScriptedAuth;

#[async_trait]
impl AdminAuthenticator for ScriptedAuth {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		match authorization {
			Some("Bearer admin") => Ok(AdminIdentity::new(
				AdministratorId::parse("admin-42").expect("id"),
			)),
			Some("Bearer forbidden") => Err(AdminAuthError::Forbidden),
			Some("Bearer mfa") => Err(AdminAuthError::InsufficientUserAuthentication),
			Some("Bearer down") => Err(AdminAuthError::Unavailable),
			_ => Err(AdminAuthError::Unauthenticated),
		}
	}
}

struct Api {
	adapters: AuditAdapters,
	router: Router,
}

fn api() -> Api {
	let adapters = AuditAdapters::in_memory().with_admin_token(Some(STATIC_TOKEN));
	let router = build_router(adapters.http_state());
	Api { adapters, router }
}

fn scripted_api() -> Api {
	let mut adapters = AuditAdapters::in_memory();
	adapters.admin_authenticator = Arc::new(ScriptedAuth);
	let router = build_router(adapters.http_state());
	Api { adapters, router }
}

fn event(
	n: u64,
	origin: OriginContext,
	kind: &str,
	sub: Option<&str>,
	client: Option<&str>,
	occurred_at: i64,
) -> CentralEvent {
	CentralEvent::register(
		NewCentralEvent {
			source_event_id: EventId::parse(&format!("00000000-0000-4000-8000-{n:012x}"))
				.expect("id"),
			origin,
			event_type: EventType::parse(kind).expect("tipo"),
			subject: sub.map(|s| Subject::parse(s).expect("sub")),
			client_id: client.map(|c| ClientId::parse(c).expect("client_id")),
			ip: sub.map(|_| ClientIp::parse("203.0.113.7").expect("ip")),
			occurred_at: Timestamp::from_epoch_secs(occurred_at),
			payload: json!({"n": n}),
		},
		Timestamp::from_epoch_secs(occurred_at + 1),
	)
}

impl Api {
	async fn seed(&self, events: &[CentralEvent]) {
		let mut tx = self.adapters.unit_of_work.begin().await.expect("tx");
		for event in events {
			assert!(tx.central_events().insert_if_absent(event).await.unwrap());
		}
		tx.commit().await.expect("commit");
	}

	/// Los eventos del antecedente de US-002: 150 del `sub` de
	/// `authentication` y `authorization`, del 1 al 7 de diciembre.
	async fn seed_us002(&self) {
		let events: Vec<CentralEvent> = (1..=150_u64)
			.map(|n| {
				let origin = if n % 2 == 0 {
					OriginContext::Authorization
				} else {
					OriginContext::Authentication
				};
				let at = DEC_1 + i64::try_from(n % 7).unwrap() * DAY + i64::try_from(n).unwrap();
				event(n, origin, "login_failed", Some(SUB), Some("app-fletes"), at)
			})
			.collect();
		self.seed(&events).await;
	}

	async fn get(&self, uri: &str, authorization: Option<&str>) -> (StatusCode, HeaderMap, Value) {
		let mut request = Request::builder().uri(uri);
		if let Some(value) = authorization {
			request = request.header(header::AUTHORIZATION, value);
		}
		let response = self
			.router
			.clone()
			.oneshot(request.body(Body::empty()).expect("request"))
			.await
			.expect("response");
		read(response).await
	}

	async fn admin(&self, uri: &str) -> (StatusCode, HeaderMap, Value) {
		self.get(uri, Some(&format!("Bearer {STATIC_TOKEN}"))).await
	}
}

async fn read(response: Response<Body>) -> (StatusCode, HeaderMap, Value) {
	let status = response.status();
	let headers = response.headers().clone();
	let bytes = response
		.into_body()
		.collect()
		.await
		.expect("body")
		.to_bytes();
	let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	(status, headers, body)
}

fn events_of(body: &Value) -> &Vec<Value> {
	body["events"].as_array().expect("events")
}

fn header_of(headers: &HeaderMap, name: header::HeaderName) -> &str {
	headers
		.get(name)
		.and_then(|value| value.to_str().ok())
		.unwrap_or("")
}

fn assert_common_headers(headers: &HeaderMap, context: &str) {
	assert_eq!(
		header_of(headers, header::STRICT_TRANSPORT_SECURITY),
		"max-age=31536000; includeSubDomains",
		"{context}"
	);
	assert_eq!(
		header_of(headers, header::X_CONTENT_TYPE_OPTIONS),
		"nosniff",
		"{context}"
	);
	assert_eq!(
		header_of(headers, header::REFERRER_POLICY),
		"no-referrer",
		"{context}"
	);
	assert!(
		header_of(headers, header::CONTENT_SECURITY_POLICY).contains("frame-ancestors 'none'"),
		"{context}"
	);
}

// ---- FR-008, FR-083: autenticación ---------------------------------------------

// FR-008: sin token, 401 `unauthenticated` y ningún evento
#[tokio::test]
async fn a_request_without_a_token_is_unauthenticated() {
	let api = api();
	api.seed_us002().await;
	let (status, headers, body) = api.get("/admin/security-events", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "unauthenticated");
	assert!(body.get("events").is_none());
	assert_eq!(header_of(&headers, header::WWW_AUTHENTICATE), "Bearer");
}

// FR-008 (desviación del token estático): un token equivocado o sin el
// esquema Bearer es 401, y sin token configurado la API está cerrada
#[tokio::test]
async fn wrong_tokens_and_a_closed_api_deny_everything() {
	let api = api();
	for authorization in ["Bearer otro", "Basic abc", STATIC_TOKEN, "Bearer "] {
		let (status, _, body) = api.get("/admin/security-events", Some(authorization)).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization}");
		assert_eq!(body["error"], "unauthenticated");
	}
	let closed = Api {
		adapters: AuditAdapters::in_memory(),
		router: build_router(AuditAdapters::in_memory().http_state()),
	};
	let (status, _, _) = closed
		.get(
			"/admin/security-events",
			Some(&format!("Bearer {STATIC_TOKEN}")),
		)
		.await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// FR-008: falta mfa, 401 con `acr_values="mfa"`
#[tokio::test]
async fn a_token_without_mfa_says_how_to_get_it() {
	let api = scripted_api();
	let (status, headers, body) = api.get("/admin/security-events", Some("Bearer mfa")).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "insufficient_user_authentication");
	assert!(body.get("events").is_none());
	let challenge = header_of(&headers, header::WWW_AUTHENTICATE);
	assert!(challenge.contains(r#"acr_values="mfa""#), "{challenge}");
}

// FR-008: una cuenta activa sin el rol de administrador es 403
#[tokio::test]
async fn an_account_that_is_not_an_administrator_is_forbidden() {
	let api = scripted_api();
	let (status, _, body) = api
		.get("/admin/security-events", Some("Bearer forbidden"))
		.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	assert_eq!(body["error"], "forbidden");
	assert!(body.get("events").is_none());
}

// FR-083 / BR-025: la dependencia no responde, 503 y falla cerrado
#[tokio::test]
async fn an_unavailable_dependency_fails_closed_with_503() {
	let api = scripted_api();
	api.seed(&[event(
		1,
		OriginContext::KeyManagement,
		"key_revoked",
		None,
		None,
		DEC_1,
	)])
	.await;
	let (status, _, body) = api.get("/admin/security-events", Some("Bearer down")).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["error"], "temporarily_unavailable");
	assert!(body.get("events").is_none());
}

// ---- FR-006: filtros, orden y paginación ------------------------------------------

#[tokio::test]
async fn the_copy_is_returned_newest_first_with_every_field() {
	let api = api();
	api.seed(&[
		event(
			1,
			OriginContext::Authentication,
			"login_failed",
			Some(SUB),
			Some("app-fletes"),
			DEC_1,
		),
		event(
			2,
			OriginContext::KeyManagement,
			"key_revoked",
			None,
			None,
			DEC_1 + 10,
		),
	])
	.await;
	let (status, _, body) = api.admin("/admin/security-events").await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["page"], 1);
	assert_eq!(body["page_size"], 100);
	assert_eq!(body["has_more"], false);
	let events = events_of(&body);
	assert_eq!(events.len(), 2);
	assert_eq!(events[0]["source_context"], "key-management");
	assert_eq!(events[0]["event_type"], "key_revoked");
	assert!(events[0].get("sub").is_none() && events[0].get("ip").is_none());
	assert_eq!(events[0]["payload"], json!({"n": 2}));
	assert_eq!(events[1]["source_context"], "authentication");
	assert_eq!(events[1]["sub"], SUB);
	assert_eq!(events[1]["client_id"], "app-fletes");
	assert_eq!(events[1]["ip"], "203.0.113.7");
	assert_eq!(events[1]["occurred_at"], DEC_1);
	assert_eq!(events[1]["stored_at"], DEC_1 + 1);
	assert_eq!(
		events[1]["source_event_id"],
		"00000000-0000-4000-8000-000000000001"
	);
}

// FR-006: filtros combinados devuelven solo lo que cumple todos
#[tokio::test]
async fn combined_filters_return_only_what_meets_all_of_them() {
	let api = api();
	api.seed_us002().await;
	let (status, _, body) = api
		.admin(&format!(
			"/admin/security-events?sub={SUB}&context=authorization&from=2026-12-05&to=2026-12-07"
		))
		.await;
	assert_eq!(status, StatusCode::OK);
	let events = events_of(&body);
	assert!(!events.is_empty());
	let from = DEC_1 + 4 * DAY;
	let to = DEC_1 + 7 * DAY - 1;
	for event in events {
		assert_eq!(event["source_context"], "authorization");
		assert_eq!(event["sub"], SUB);
		let at = event["occurred_at"].as_i64().unwrap();
		assert!((from..=to).contains(&at), "{at}");
	}
	let instants: Vec<i64> = events
		.iter()
		.map(|e| e["occurred_at"].as_i64().unwrap())
		.collect();
	let mut sorted = instants.clone();
	sorted.sort_unstable_by(|a, b| b.cmp(a));
	assert_eq!(instants, sorted);
}

/// Cuántos eventos devuelve la consulta con esos parámetros.
async fn count(api: &Api, query: &str) -> usize {
	let (status, _, body) = api.admin(&format!("/admin/security-events?{query}")).await;
	assert_eq!(status, StatusCode::OK, "{query}");
	events_of(&body).len()
}

// FR-006: cada filtro se puede usar solo (y `to` con fecha cubre el día completo)
#[tokio::test]
async fn each_filter_works_alone() {
	let api = api();
	api.seed(&[
		event(
			1,
			OriginContext::Authentication,
			"login_failed",
			Some(SUB),
			Some("app-fletes"),
			DEC_1,
		),
		event(
			2,
			OriginContext::Authorization,
			"code_reuse",
			Some(OTHER_SUB),
			Some("app-tienda"),
			DEC_1 + DAY + 3_600,
		),
		event(
			3,
			OriginContext::KeyManagement,
			"rotation_failed",
			None,
			None,
			DEC_1 + 2 * DAY,
		),
	])
	.await;
	assert_eq!(count(&api, "context=key-management").await, 1);
	assert_eq!(count(&api, "client_id=app-tienda").await, 1);
	assert_eq!(count(&api, "event_type=login_failed").await, 1);
	assert_eq!(count(&api, &format!("sub={OTHER_SUB}")).await, 1);
	assert_eq!(count(&api, "from=2026-12-02").await, 2);
	assert_eq!(count(&api, "to=2026-12-01").await, 1);
	assert_eq!(count(&api, "to=2026-12-01T00:00:00Z").await, 1);
	assert_eq!(count(&api, "to=2026-11-30").await, 0);
}

// FR-006: 150 eventos, páginas de 100 y 50
#[tokio::test]
async fn pages_hold_one_hundred_events() {
	let api = api();
	api.seed_us002().await;
	let uri = format!("/admin/security-events?sub={SUB}");
	let (_, _, first) = api.admin(&uri).await;
	assert_eq!(events_of(&first).len(), 100);
	assert_eq!(first["has_more"], true);
	let (_, _, second) = api.admin(&format!("{uri}&page=2")).await;
	assert_eq!(events_of(&second).len(), 50);
	assert_eq!(second["page"], 2);
	assert_eq!(second["has_more"], false);
	let (_, _, third) = api.admin(&format!("{uri}&page=3")).await;
	assert!(events_of(&third).is_empty());
	// sin filtros: todo, también en páginas de 100
	let (_, _, all) = api.admin("/admin/security-events").await;
	assert_eq!(events_of(&all).len(), 100);
}

// FR-007: un filtro inválido es 400 `invalid_request` y no ejecuta la consulta
#[tokio::test]
async fn an_invalid_filter_is_a_400_invalid_request() {
	let api = api();
	api.seed_us002().await;
	for query in [
		"from=ayer",
		"to=2026-02-30",
		"from=2026-12-07T10:00:00",
		"context=billing",
		"sub=7f3c%E2%80%A6",
		"client_id=",
		"event_type=con%20espacio",
		"page=0",
		"page=abc",
	] {
		let (status, headers, body) = api.admin(&format!("/admin/security-events?{query}")).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
		assert_eq!(body["error"], "invalid_request", "{query}");
		assert!(body.get("events").is_none(), "{query}");
		assert_common_headers(&headers, query);
	}
}

// FR-008: la autenticación precede a la validación de filtros
#[tokio::test]
async fn authentication_comes_before_filter_validation() {
	let api = api();
	let (status, _, body) = api.get("/admin/security-events?from=ayer", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "unauthenticated");
}

// NFR-005: el error de un filtro no repite su valor
#[tokio::test]
async fn the_error_never_echoes_the_filter_value() {
	let api = api();
	let (_, _, body) = api
		.admin("/admin/security-events?sub=dato-personal-xyz")
		.await;
	assert!(!body.to_string().contains("dato-personal-xyz"), "{body}");
}

// ---- US-010: cabeceras de seguridad comunes -------------------------------------------

// FR-030 a FR-033: toda respuesta las lleva, también 200, 400, 401, 404 y 405
#[tokio::test]
async fn every_response_carries_the_common_headers() {
	let api = api();
	let admin = format!("Bearer {STATIC_TOKEN}");
	let cases: [(&str, Option<&str>, &str); 4] = [
		("/admin/security-events", Some(admin.as_str()), "200"),
		("/admin/security-events", None, "401"),
		(
			"/admin/security-events?from=ayer",
			Some(admin.as_str()),
			"400",
		),
		("/no-existe", Some(admin.as_str()), "404"),
	];
	for (uri, authorization, label) in cases {
		let (_, headers, _) = api.get(uri, authorization).await;
		assert_common_headers(&headers, label);
	}
	// método no admitido
	let response = api
		.router
		.clone()
		.oneshot(
			Request::builder()
				.method("POST")
				.uri("/admin/security-events")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
	assert_common_headers(response.headers(), "405");
}

// FR-033: la CSP común es solo `frame-ancestors 'none'` (BR-028)
#[tokio::test]
async fn the_common_csp_is_frame_ancestors_none() {
	let api = api();
	let (_, headers, _) = api.admin("/admin/security-events").await;
	assert_eq!(
		header_of(&headers, header::CONTENT_SECURITY_POLICY),
		"frame-ancestors 'none'"
	);
}

// FR-035: la consulta de la copia (con `sub`) y sus errores no se cachean
#[tokio::test]
async fn admin_responses_are_never_cached() {
	let api = api();
	api.seed_us002().await;
	let admin = format!("Bearer {STATIC_TOKEN}");
	for (uri, authorization) in [
		(
			format!("/admin/security-events?sub={SUB}"),
			Some(admin.as_str()),
		),
		("/admin/security-events".to_owned(), None),
		(
			"/admin/security-events?page=0".to_owned(),
			Some(admin.as_str()),
		),
	] {
		let (_, headers, _) = api.get(&uri, authorization).await;
		assert_eq!(
			header_of(&headers, header::CACHE_CONTROL),
			"no-store",
			"{uri}"
		);
	}
}

/// Router de prueba con pantallas que definen su propia CSP.
fn screens_router() -> Router {
	Router::new()
		.route(
			"/hardened",
			get(|| async {
				(
					[(
						header::CONTENT_SECURITY_POLICY,
						"default-src 'none'; script-src 'self'",
					)],
					"pantalla",
				)
			}),
		)
		.route(
			"/lax",
			get(|| async {
				(
					[(
						header::CONTENT_SECURITY_POLICY,
						"default-src 'self'; frame-ancestors *",
					)],
					"pantalla",
				)
			}),
		)
		.route("/plain", get(|| async { "pantalla" }))
		.layer(middleware::map_response(apply_common_headers))
}

async fn csp_of(uri: &str) -> Vec<String> {
	let response = screens_router()
		.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
		.await
		.unwrap();
	response
		.headers()
		.get_all(header::CONTENT_SECURITY_POLICY)
		.iter()
		.map(|v| v.to_str().unwrap().to_owned())
		.collect()
}

// FR-034: una pantalla endurece su CSP sin relajarla
#[tokio::test]
async fn a_screen_csp_is_hardened_and_never_relaxed() {
	// conserva sus directivas y añade `frame-ancestors 'none'`
	assert_eq!(
		csp_of("/hardened").await,
		["default-src 'none'; script-src 'self'; frame-ancestors 'none'"]
	);
	// un `frame-ancestors` más laxo se sustituye
	assert_eq!(
		csp_of("/lax").await,
		["default-src 'self'; frame-ancestors 'none'"]
	);
	// sin CSP propia, la común (una sola cabecera)
	assert_eq!(csp_of("/plain").await, ["frame-ancestors 'none'"]);
}
