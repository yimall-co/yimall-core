//! US-022 / decisión 14 y cableado de T-05: `GET /admin/accounts/audit-events`
//! y el router completo con `identity-and-accounts` (sin colisión de rutas,
//! relay del *outbox* hacia la copia central, `reject_blocked_ip` en el alta
//! abierta). Memoria, reloj manual y buzón de desarrollo.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use backends::MemoryBackend;
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::app::{
	Adapters, AuditSecurity, IdentityAccounts, KeyManagement, KeyManagementAdapters,
	build_app_with_identity,
};
use identity_provider::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, ClientIp, DetectionType, IpBlock, IpBlockId, OriginContext,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::identity_and_accounts::application::ports::AUDIT_PAGE_SIZE;
use identity_provider::identity_and_accounts::domain::{AccountState, AdminRole};
use identity_provider::identity_and_accounts::interface::http::{AUDIT_EVENTS_PATH, build_router};
use identity_provider::key_management::infrastructure::config::KeyManagementConfig;
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "token-de-administracion-0123456789";
const ISSUER: &str = "https://idp.yimall.co";
const IP: &str = "203.0.113.9";

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	text: String,
}

impl Reply {
	fn json(&self) -> Value {
		serde_json::from_str(&self.text).unwrap_or(Value::Null)
	}

	fn header(&self, name: header::HeaderName) -> &str {
		self.headers
			.get(name)
			.and_then(|v| v.to_str().ok())
			.unwrap_or("")
	}
}

async fn call(router: &Router, request: Request<Body>) -> Reply {
	let response = router.clone().oneshot(request).await.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = body.collect().await.unwrap().to_bytes();
	Reply {
		status: parts.status,
		headers: parts.headers,
		text: String::from_utf8_lossy(&bytes).into_owned(),
	}
}

fn request(method: Method, uri: &str, token: Option<&str>, body: Option<&str>) -> Request<Body> {
	let mut builder = Request::builder().method(method).uri(uri);
	if let Some(token) = token {
		builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	if body.is_some() {
		builder = builder.header(header::CONTENT_TYPE, "application/json");
		builder = builder.header(header::USER_AGENT, "Nave\tgador/1.0");
	}
	let mut request = builder
		.body(Body::from(body.unwrap_or("").to_owned()))
		.unwrap();
	request.extensions_mut().insert(ConnectInfo(
		format!("{IP}:5000").parse::<SocketAddr>().unwrap(),
	));
	request
}

struct Api {
	backend: MemoryBackend,
	harness: Harness,
	router: Router,
}

impl Api {
	fn new() -> Self {
		let backend = MemoryBackend::new();
		let harness = Harness::from_adapters(
			backend.adapters().with_admin_token(Some(TOKEN)),
			backend.uow(),
		);
		let router = build_router(harness.adapters.http_state());
		Self {
			backend,
			harness,
			router,
		}
	}

	async fn audit(&self, query: &str, token: Option<&str>) -> Reply {
		let uri = format!("{AUDIT_EVENTS_PATH}{query}");
		call(&self.router, request(Method::GET, &uri, token, None)).await
	}

	async fn register(&self, email: &str) -> Reply {
		let body = json!({
			"email": email, "given_name": "Ana", "family_name": "Gómez",
			"birth_date": "1990-01-01", "password": PASSWORD, "accept_terms": true,
		})
		.to_string();
		call(
			&self.router,
			request(Method::POST, "/accounts/register", None, Some(&body)),
		)
		.await
	}
}

// FR-063: sin credencial o inválida, 401 y nada de datos
#[tokio::test]
async fn the_audit_route_requires_the_administrator() {
	let api = Api::new();
	for token in [None, Some("otro-token-que-no-es")] {
		let reply = api.audit("", token).await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
		assert_eq!(reply.json()["error"], "unauthenticated");
		assert!(!reply.text.contains("events"));
		assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
	}
	// La consulta denegada no se audita (no hubo administrador).
	let reply = api.audit("", Some(TOKEN)).await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.json()["events"], json!([]));
}

// FR-074, FR-105: el alta deja IP del socket y navegador saneado; la consulta
// los muestra y se audita a sí misma; cabeceras comunes
#[tokio::test]
async fn registering_leaves_a_queryable_trail_and_each_query_audits_itself() {
	let api = Api::new();
	assert_eq!(
		api.register("ana@yimall.co").await.status,
		StatusCode::ACCEPTED
	);
	let reply = api.audit("", Some(TOKEN)).await;
	assert_eq!(reply.status, StatusCode::OK);
	for (name, expected) in [
		(header::CACHE_CONTROL, "no-store"),
		(header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
		(header::REFERRER_POLICY, "no-referrer"),
	] {
		assert_eq!(reply.header(name), expected);
	}
	let body = reply.json();
	assert_eq!(body["page"], 1);
	assert_eq!(body["page_size"], AUDIT_PAGE_SIZE);
	assert_eq!(body["has_more"], false);
	let events = body["events"].as_array().unwrap();
	let types: Vec<_> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
	assert_eq!(
		types,
		["registration_code_sent", "account_registered"],
		"más reciente primero"
	);
	assert_eq!(events[0]["ip"], IP);
	assert_eq!(events[0]["ip_absent"], false);
	assert_eq!(events[0]["user_agent"], "Navegador/1.0");
	assert_eq!(events[0]["actor"]["type"], "account");
	assert!(events[0]["sub"].as_str().unwrap().len() == 36);
	// Nada de perfil ni credenciales en la respuesta.
	for forbidden in ["ana@yimall.co", "Gómez", PASSWORD, "argon2"] {
		assert!(!reply.text.contains(forbidden), "{forbidden}");
	}
	// La consulta anterior quedó registrada.
	let second = api.audit("?type=audit_queried", Some(TOKEN)).await.json();
	let queried = second["events"].as_array().unwrap();
	assert_eq!(queried.len(), 1);
	assert_eq!(queried[0]["actor"]["type"], "administrator");
	assert_eq!(queried[0]["ip"], IP);
	assert_eq!(queried[0]["sub"], Value::Null);
}

// Filtros inválidos: 400 que nombra el parámetro, nunca el valor; no se audita
#[tokio::test]
async fn invalid_filters_name_the_parameter_but_not_the_value() {
	let api = Api::new();
	for (query, parameter) in [
		("?type=inventado", "type"),
		("?sub=no-es-uuid-secreto", "sub"),
		("?ip=999.1.1.1", "ip"),
		("?from=ayer-secreto", "from"),
		("?to=2026-02-30", "to"),
		("?page=0", "page"),
		("?page=abc", "page"),
	] {
		let reply = api.audit(query, Some(TOKEN)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{query}");
		assert_eq!(reply.json()["error"], "invalid_request");
		let description = reply.json()["error_description"]
			.as_str()
			.unwrap()
			.to_owned();
		assert!(description.contains(parameter), "{description}");
		assert!(!description.contains("secreto") && !description.contains("999"));
		assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
	}
	assert_eq!(
		api.audit("?type=audit_queried", Some(TOKEN)).await.json()["events"],
		json!([])
	);
}

// US-022: páginas de 100 por `?page=N` con `has_more`
#[tokio::test]
async fn the_route_pages_by_one_hundred() {
	let api = Api::new();
	let ana = api
		.harness
		.seed_credentials(
			"ana@yimall.co",
			PASSWORD,
			AccountState::Active,
			AdminRole::NotGranted,
		)
		.await;
	let query = api.harness.adapters.query_account();
	for _ in 0..(AUDIT_PAGE_SIZE + 3) {
		query.execute(ana.id()).await.unwrap();
	}
	let first = api.audit("?type=account_queried", Some(TOKEN)).await.json();
	assert_eq!(first["events"].as_array().unwrap().len(), 100);
	assert_eq!(first["has_more"], true);
	let second = api
		.audit("?type=account_queried&page=2", Some(TOKEN))
		.await
		.json();
	assert_eq!(second["events"].as_array().unwrap().len(), 3);
	assert_eq!(second["has_more"], false);
	assert_eq!(second["page"], 2);
}

// BR-025: si la consulta no se puede auditar no hay datos (503)
#[tokio::test]
async fn an_unauditable_query_answers_503_with_no_data() {
	let api = Api::new();
	assert_eq!(
		api.register("ana@yimall.co").await.status,
		StatusCode::ACCEPTED
	);
	api.backend.store().fail_next_commit();
	let reply = api.audit("", Some(TOKEN)).await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(!reply.text.contains("account_registered") && !reply.text.contains("events"));
	assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
	// Recuperado, vuelve a responder.
	assert_eq!(api.audit("", Some(TOKEN)).await.status, StatusCode::OK);
}

// Solo GET
#[tokio::test]
async fn the_audit_route_only_answers_get() {
	let api = Api::new();
	let reply = call(
		&api.router,
		request(Method::POST, AUDIT_EVENTS_PATH, Some(TOKEN), Some("{}")),
	)
	.await;
	assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
}

fn app_config() -> AppConfig {
	AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "sin-uso.pem".into(),
		tls_key_path: "sin-uso.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: Some(TOKEN.to_owned()),
		max_body_bytes: 64 * 1024,
		database_url: None,
		context_databases: Default::default(),
	}
}

struct Full {
	router: Router,
	audit: AuditSecurity,
	identity: IdentityAccounts,
}

async fn full() -> Full {
	let config = app_config();
	let audit = AuditSecurity::in_memory(
		&config,
		&AuditConfig::from_lookup(|_| None).expect("configuración"),
		ISSUER,
	);
	let identity = IdentityAccounts::in_memory(&config, &audit, |_| None).expect("identidad");
	let key_config = KeyManagementConfig::from_lookup(|_| None);
	let km = KeyManagement::start(KeyManagementAdapters::in_memory(&key_config))
		.await
		.unwrap();
	audit.connect_key_management(&km);
	let router = build_app_with_identity(
		&config,
		Adapters::in_memory(&config),
		&km,
		ISSUER,
		&audit,
		&identity,
	);
	Full {
		router,
		audit,
		identity,
	}
}

fn register_request() -> Request<Body> {
	let body = json!({
		"email": "ana@yimall.co", "given_name": "Ana", "family_name": "Gómez",
		"birth_date": "1990-01-01", "password": PASSWORD, "accept_terms": true,
	})
	.to_string();
	request(Method::POST, "/accounts/register", None, Some(&body))
}

// El router completo se arma sin choque de rutas (axum entra en pánico si dos
// coinciden); el alta llega a la copia central por el relay de identidad
#[tokio::test(flavor = "multi_thread")]
async fn the_full_app_mounts_identity_and_feeds_the_central_copy() {
	let app = full().await;
	assert_eq!(
		call(&app.router, register_request()).await.status,
		StatusCode::ACCEPTED
	);
	// Las demás rutas siguen donde estaban.
	for path in ["/admin/security-audit-events", "/admin/audit-events"] {
		let reply = call(&app.router, request(Method::GET, path, Some(TOKEN), None)).await;
		assert_eq!(reply.status, StatusCode::OK, "{path}");
	}
	let reply = call(
		&app.router,
		request(Method::GET, AUDIT_EVENTS_PATH, Some(TOKEN), None),
	)
	.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.json()["events"].as_array().unwrap().len(), 2);
	// El relay del contexto entrega a la copia central.
	let relay = app.identity.outbox_relay();
	for _ in 0..10 {
		if !relay.poll_once().await.unwrap().progress() {
			break;
		}
	}
	let central = app
		.audit
		.adapters
		.queries
		.search(&Default::default(), 1)
		.await
		.unwrap();
	let origins: Vec<_> = central.events.iter().map(|e| e.origin()).collect();
	assert_eq!(central.events.len(), 2);
	assert!(
		origins
			.iter()
			.all(|o| *o == OriginContext::IdentityAndAccounts)
	);
}

// FR-028: una IP bloqueada recibe 429 en el alta abierta, sin procesarla
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_ip_cannot_self_register() {
	let app = full().await;
	let at = Timestamp::from_epoch_secs(
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.unwrap()
			.as_secs() as i64,
	);
	let ip = ClientIp::parse(IP).unwrap();
	let alert = Alert::raise_threshold(
		AlertId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
		DetectionType::IpManyAccounts,
		AlertSubject::Ip(ip),
		55,
		21,
		at,
	)
	.unwrap();
	let block = IpBlock::start(
		IpBlockId::parse("00000000-0000-4000-8000-00000000b001").unwrap(),
		ip,
		alert.id().clone(),
		at,
	);
	let mut tx = app.audit.adapters.unit_of_work.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.ip_blocks().save(&block).await.unwrap();
	tx.commit().await.unwrap();
	let reply = call(&app.router, register_request()).await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert!(reply.headers.contains_key(header::RETRY_AFTER));
	// No se procesó: ni cuenta ni evento.
	let events = call(
		&app.router,
		request(Method::GET, AUDIT_EVENTS_PATH, Some(TOKEN), None),
	)
	.await
	.json();
	assert_eq!(events["events"], json!([]));
}
