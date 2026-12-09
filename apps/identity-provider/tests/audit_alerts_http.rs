//! `GET /admin/alerts` (US-006, FR-016, FR-017, FR-008, FR-083) sobre el
//! router propio con almacenamiento en memoria: autenticación, filtros,
//! campos, orden, paginación y cabeceras comunes.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, Response, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use identity_provider::audit_and_security::domain::{
	AdministratorId, Alert, AlertId, AlertSubject, ClientId, ClientIp, DetectionType, Kid,
	OperationalFailureKind, OriginContext, Subject,
};
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::audit_and_security::interface::http::build_router;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const STATIC_TOKEN: &str = "token-de-administracion-0123456789";
const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
const OTHER_SUB: &str = "11111111-2222-4333-8444-555555555555";
/// 2026-12-07T00:00:00Z.
const DEC_7: i64 = 1_796_601_600;
const DAY: i64 = 86_400;

/// Autenticador guionado por el valor del token.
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

fn alert_id(n: u64) -> AlertId {
	AlertId::parse(&format!("00000000-0000-4000-8000-{n:012x}")).expect("id")
}

fn at(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

fn ip_alert(n: u64, ip: &str, secs: i64) -> Alert {
	Alert::raise_threshold(
		alert_id(n),
		DetectionType::IpManyAccounts,
		AlertSubject::Ip(ClientIp::parse(ip).expect("ip")),
		50,
		20,
		at(secs),
	)
	.expect("alerta")
}

fn account_alert(n: u64, sub: &str, secs: i64) -> Alert {
	Alert::raise_threshold(
		alert_id(n),
		DetectionType::AccountManyIps,
		AlertSubject::Account(Subject::parse(sub).expect("sub")),
		60,
		12,
		at(secs),
	)
	.expect("alerta")
}

fn reuse_alert(n: u64, client: &str, secs: i64) -> Alert {
	Alert::raise_fact(
		alert_id(n),
		DetectionType::CredentialReuse,
		AlertSubject::Client(ClientId::parse(client).expect("client_id")),
		None,
		at(secs),
	)
	.expect("alerta")
}

fn operational_alert(n: u64, kid: &str, secs: i64) -> Alert {
	Alert::raise_fact(
		alert_id(n),
		DetectionType::OperationalFailure,
		AlertSubject::Key(Kid::parse(kid).expect("kid")),
		Some(OperationalFailureKind::RotationFailure),
		at(secs),
	)
	.expect("alerta")
}

impl Api {
	async fn seed(&self, alerts: &[Alert]) {
		let mut tx = self.adapters.unit_of_work.begin().await.expect("tx");
		for alert in alerts {
			tx.alerts().insert(alert).await.expect("insertar");
		}
		tx.commit().await.expect("commit");
	}

	/// Antecedente de US-006: una alerta de cada una de tres detecciones.
	async fn seed_us006(&self) {
		self.seed(&[
			ip_alert(1, "203.0.113.7", DEC_7 + 100),
			account_alert(2, SUB, DEC_7 + 200),
			reuse_alert(3, "app-fletes", DEC_7 + 300),
		])
		.await;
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

fn alerts_of(body: &Value) -> &Vec<Value> {
	body["alerts"].as_array().expect("alerts")
}

fn header_of(headers: &HeaderMap, name: header::HeaderName) -> &str {
	headers
		.get(name)
		.and_then(|value| value.to_str().ok())
		.unwrap_or("")
}

fn types_of(body: &Value) -> Vec<&str> {
	alerts_of(body)
		.iter()
		.map(|alert| alert["type"].as_str().expect("type"))
		.collect()
}

// ---- FR-008, FR-083: autenticación -----------------------------------------

#[tokio::test]
async fn no_token_wrong_token_or_closed_api_is_unauthenticated() {
	let api = api();
	api.seed_us006().await;
	let (status, headers, body) = api.get("/admin/alerts", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "unauthenticated");
	assert!(body.get("alerts").is_none());
	assert_eq!(header_of(&headers, header::WWW_AUTHENTICATE), "Bearer");
	for authorization in ["Bearer otro", "Basic abc", STATIC_TOKEN] {
		let (status, _, _) = api.get("/admin/alerts", Some(authorization)).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization}");
	}
	let closed = AuditAdapters::in_memory();
	let router = build_router(closed.http_state());
	let closed = Api {
		adapters: closed,
		router,
	};
	let (status, _, _) = closed
		.get("/admin/alerts", Some(&format!("Bearer {STATIC_TOKEN}")))
		.await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// FR-008: sin mfa no hay acceso (US-006)
#[tokio::test]
async fn a_token_without_mfa_is_insufficient_user_authentication() {
	let api = scripted_api();
	api.seed_us006().await;
	let (status, headers, body) = api.get("/admin/alerts", Some("Bearer mfa")).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "insufficient_user_authentication");
	assert!(body.get("alerts").is_none());
	assert!(header_of(&headers, header::WWW_AUTHENTICATE).contains(r#"acr_values="mfa""#));
}

#[tokio::test]
async fn a_non_administrator_is_forbidden_and_a_dependency_outage_fails_closed() {
	let api = scripted_api();
	api.seed_us006().await;
	let (status, _, body) = api.get("/admin/alerts", Some("Bearer forbidden")).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	assert_eq!(body["error"], "forbidden");
	let (status, _, body) = api.get("/admin/alerts", Some("Bearer down")).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["error"], "temporarily_unavailable");
	assert!(body.get("alerts").is_none());
}

// ---- FR-017: campos, orden y filtros ----------------------------------------

// FR-017: campos de cada alerta, más reciente primero; las de umbral traen
// ventana
#[tokio::test]
async fn alerts_carry_their_fields_newest_first() {
	let api = api();
	api.seed_us006().await;
	api.seed(&[operational_alert(4, "k-2026-12", DEC_7 + 400)])
		.await;
	let (status, headers, body) = api.admin("/admin/alerts").await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["page"], 1);
	assert_eq!(body["page_size"], 100);
	assert_eq!(body["has_more"], false);
	assert_eq!(
		types_of(&body),
		[
			"operational_failure",
			"credential_reuse",
			"account_many_ips",
			"ip_many_accounts"
		]
	);
	let alerts = alerts_of(&body);
	// por hecho: id, tipo, sujeto e instante; sin ventana ni umbral
	assert_eq!(alerts[0]["id"], "00000000-0000-4000-8000-000000000004");
	assert_eq!(alerts[0]["subject"], json!({"kid": "k-2026-12"}));
	assert_eq!(alerts[0]["occurred_at"], DEC_7 + 400);
	assert_eq!(alerts[1]["subject"], json!({"client_id": "app-fletes"}));
	for fact in &alerts[..2] {
		for absent in ["window_start", "window_end", "threshold", "observed"] {
			assert!(fact.get(absent).is_none(), "{absent}");
		}
	}
	// de umbral: ventana (15 o 60 minutos), umbral y conteos observados
	assert_eq!(alerts[2]["subject"], json!({"sub": SUB}));
	assert_eq!(alerts[2]["window_end"], DEC_7 + 200);
	assert_eq!(alerts[2]["window_start"], DEC_7 + 200 - 3_600);
	assert_eq!(
		alerts[2]["threshold"],
		json!({"failures": 50, "distinct": 10})
	);
	assert_eq!(
		alerts[2]["observed"],
		json!({"failures": 60, "distinct": 12})
	);
	assert_eq!(alerts[3]["subject"], json!({"ip": "203.0.113.7"}));
	assert_eq!(alerts[3]["window_start"], DEC_7 + 100 - 900);
	assert_eq!(
		alerts[3]["observed"],
		json!({"failures": 50, "distinct": 20})
	);
	// FR-035 y cabeceras comunes (FR-030 a FR-034)
	assert_eq!(header_of(&headers, header::CACHE_CONTROL), "no-store");
	assert_eq!(
		header_of(&headers, header::STRICT_TRANSPORT_SECURITY),
		"max-age=31536000; includeSubDomains"
	);
	assert!(
		header_of(&headers, header::CONTENT_SECURITY_POLICY).contains("frame-ancestors 'none'")
	);
}

// FR-017: una consulta sin alertas es una página vacía, no un error
#[tokio::test]
async fn no_alerts_is_an_empty_page() {
	let api = api();
	let (status, _, body) = api.admin("/admin/alerts").await;
	assert_eq!(status, StatusCode::OK);
	assert!(alerts_of(&body).is_empty());
	assert_eq!(body["has_more"], false);
}

// US-006: filtrar por cada criterio
#[tokio::test]
async fn each_filter_returns_only_its_alert() {
	let api = api();
	api.seed_us006().await;
	for (query, expected) in [
		("ip=203.0.113.7", "ip_many_accounts"),
		("ip=::ffff:203.0.113.7", "ip_many_accounts"),
		(&format!("sub={SUB}") as &str, "account_many_ips"),
		("client_id=app-fletes", "credential_reuse"),
		("type=credential_reuse", "credential_reuse"),
		("type=ip_many_accounts", "ip_many_accounts"),
	] {
		let (status, _, body) = api.admin(&format!("/admin/alerts?{query}")).await;
		assert_eq!(status, StatusCode::OK, "{query}");
		assert_eq!(types_of(&body), [expected], "{query}");
	}
	// valores sin alertas
	for query in [
		"ip=203.0.113.99".to_owned(),
		format!("sub={OTHER_SUB}"),
		"client_id=otro".to_owned(),
		"type=operational_failure".to_owned(),
	] {
		let (_, _, body) = api.admin(&format!("/admin/alerts?{query}")).await;
		assert!(alerts_of(&body).is_empty(), "{query}");
	}
}

// FR-017: combinación de filtros con Y; el rango por fecha y por instante
#[tokio::test]
async fn filters_combine_and_the_date_range_is_inclusive() {
	let api = api();
	api.seed_us006().await;
	api.seed(&[
		ip_alert(10, "203.0.113.7", DEC_7 + DAY + 5),
		reuse_alert(11, "app-fletes", DEC_7 - DAY),
	])
	.await;
	// la IP en el día 7: solo la del día 7
	let (_, _, body) = api
		.admin("/admin/alerts?ip=203.0.113.7&from=2026-12-07&to=2026-12-07")
		.await;
	assert_eq!(alerts_of(&body).len(), 1);
	assert_eq!(
		alerts_of(&body)[0]["id"],
		"00000000-0000-4000-8000-000000000001"
	);
	// `hasta` con instante exacto es inclusivo
	let to = "2026-12-07T00:05:00Z"; // DEC_7 + 300
	let (_, _, body) = api
		.admin(&format!(
			"/admin/alerts?type=credential_reuse&from=2026-12-07T00:00:00Z&to={to}"
		))
		.await;
	assert_eq!(alerts_of(&body).len(), 1);
	assert_eq!(alerts_of(&body)[0]["occurred_at"], DEC_7 + 300);
	let (_, _, body) = api
		.admin("/admin/alerts?from=2026-12-07T00:00:00Z&to=2026-12-07T23:59:59Z")
		.await;
	for alert in alerts_of(&body) {
		let secs = alert["occurred_at"].as_i64().unwrap();
		assert!((DEC_7..=DEC_7 + DAY - 1).contains(&secs));
	}
	assert_eq!(alerts_of(&body).len(), 3);
	// un `sub` y una IP a la vez no pueden coincidir en un mismo sujeto
	let (_, _, body) = api
		.admin(&format!("/admin/alerts?ip=203.0.113.7&sub={SUB}"))
		.await;
	assert!(alerts_of(&body).is_empty());
}

// FR-016: una alerta de hace 400 días sigue ahí con sus valores originales
#[tokio::test]
async fn an_old_alert_is_still_there_with_its_original_values() {
	let api = api();
	let old = DEC_7 - 400 * DAY;
	api.seed(&[ip_alert(1, "203.0.113.7", old)]).await;
	let (_, _, body) = api
		.admin("/admin/alerts?from=2025-11-02&to=2025-11-02")
		.await;
	let alerts = alerts_of(&body);
	assert_eq!(alerts.len(), 1);
	assert_eq!(alerts[0]["occurred_at"], old);
	assert_eq!(
		alerts[0]["observed"],
		json!({"failures": 50, "distinct": 20})
	);
	assert_eq!(alerts[0]["window_start"], old - 900);
}

// FR-017: páginas de 100
#[tokio::test]
async fn pages_hold_one_hundred_alerts() {
	let api = api();
	let alerts: Vec<Alert> = (1..=150_u64)
		.map(|n| reuse_alert(n, "app", DEC_7 + i64::try_from(n).unwrap()))
		.collect();
	api.seed(&alerts).await;
	let (_, _, first) = api.admin("/admin/alerts").await;
	assert_eq!(alerts_of(&first).len(), 100);
	assert_eq!(first["has_more"], true);
	assert_eq!(alerts_of(&first)[0]["occurred_at"], DEC_7 + 150);
	let (_, _, second) = api.admin("/admin/alerts?page=2").await;
	assert_eq!(second["page"], 2);
	assert_eq!(alerts_of(&second).len(), 50);
	assert_eq!(second["has_more"], false);
	assert_eq!(alerts_of(&second)[49]["occurred_at"], DEC_7 + 1);
}

// formatos inválidos: 400 que nombra el parámetro, sin repetir el valor;
// la autenticación va antes
#[tokio::test]
async fn an_invalid_filter_is_a_400_naming_the_parameter() {
	let api = api();
	api.seed_us006().await;
	for (query, parameter) in [
		("type=nope", "type"),
		("ip=999.1.1.1", "ip"),
		("sub=7f3c%E2%80%A6", "sub"),
		("client_id=", "client_id"),
		("from=ayer", "from"),
		("to=2026-02-30", "to"),
		("page=0", "page"),
		("page=abc", "page"),
	] {
		let (status, headers, body) = api.admin(&format!("/admin/alerts?{query}")).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
		assert_eq!(body["error"], "invalid_request");
		let description = body["error_description"].as_str().unwrap();
		assert!(
			description.contains(&format!("«{parameter}»")),
			"{description}"
		);
		assert!(!description.contains("ayer") && !description.contains("999"));
		assert_eq!(header_of(&headers, header::CACHE_CONTROL), "no-store");
	}
	let (status, _, body) = api.get("/admin/alerts?from=ayer", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["error"], "unauthenticated");
}

// De extremo a extremo: el suscriptor ingiere un fallo de rotación del
// outbox y la alerta aparece en la API
#[tokio::test]
async fn an_ingested_key_failure_shows_up_in_the_alert_api() {
	let api = api();
	let subscriber = api
		.adapters
		.central_copy_subscriber(OriginContext::KeyManagement);
	let message = OutboxMessage::from_new(
		1,
		EventId::generate().expect("id"),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "disabled_by_limit".to_owned(),
			aggregate_type: "key".to_owned(),
			aggregate_id: "k-2026-12".to_owned(),
			payload: json!({"kid": "k-2026-12"}),
			occurred_at: at(DEC_7),
		},
	);
	subscriber.ingest(&message).await.expect("ingesta");
	subscriber.ingest(&message).await.expect("redelivery");
	let (_, _, body) = api.admin("/admin/alerts").await;
	assert_eq!(alerts_of(&body).len(), 1);
	assert_eq!(alerts_of(&body)[0]["type"], "operational_failure");
	assert_eq!(alerts_of(&body)[0]["subject"], json!({"kid": "k-2026-12"}));
}
