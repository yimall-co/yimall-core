//! Cableado de `audit-and-security` en el composition root (T-07): el router
//! completo no choca con las rutas de `client-registry`, expone la auditoría
//! propia, aporta al descubrimiento SSF y arranca/apaga sus tareas.

use std::collections::HashMap;
use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use identity_provider::app::{
	AUDIT_SECURITY_EVENTS_PATH, Adapters, AuditSecurity, KeyManagement, KeyManagementAdapters,
	build_app_with_audit,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::key_management::infrastructure::config::KeyManagementConfig;
use serde_json::Value;
use tower::ServiceExt;

const ADMIN: &str = "token-de-administracion-0123456789";
const ISSUER: &str = "https://idp.yimall.co";

fn app_config() -> AppConfig {
	AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "sin-uso.pem".into(),
		tls_key_path: "sin-uso.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: Some(ADMIN.to_owned()),
		max_body_bytes: 64 * 1024,
		database_url: None,
		context_databases: Default::default(),
	}
}

fn audit_config(vars: &[(&str, &str)]) -> AuditConfig {
	let map: HashMap<String, String> = vars
		.iter()
		.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
		.collect();
	AuditConfig::from_lookup(|name| map.get(name).cloned()).expect("configuración")
}

async fn get(app: &axum::Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
	let mut builder = Request::builder().uri(path);
	if let Some(token) = token {
		builder = builder.header("Authorization", format!("Bearer {token}"));
	}
	let mut request = builder.body(Body::empty()).unwrap();
	request.extensions_mut().insert(ConnectInfo(
		"203.0.113.9:5000".parse::<SocketAddr>().unwrap(),
	));
	let response = app.clone().oneshot(request).await.unwrap();
	let status = response.status();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	(
		status,
		serde_json::from_slice(&bytes).unwrap_or(Value::Null),
	)
}

async fn app(audit: &AuditSecurity) -> axum::Router {
	let config = app_config();
	let key_config = KeyManagementConfig::from_lookup(|_| None);
	let km = KeyManagement::start(KeyManagementAdapters::in_memory(&key_config))
		.await
		.unwrap();
	audit.connect_key_management(&km);
	build_app_with_audit(&config, Adapters::in_memory(&config), &km, ISSUER, audit)
}

// El router completo se construye sin solapar rutas (axum entra en pánico si
// dos `GET /admin/audit-events` coinciden) y cada consulta responde lo suyo
#[tokio::test(flavor = "multi_thread")]
async fn both_audit_queries_coexist_on_distinct_paths() {
	let audit = AuditSecurity::in_memory(&app_config(), &audit_config(&[]), ISSUER);
	let app = app(&audit).await;
	assert_eq!(AUDIT_SECURITY_EVENTS_PATH, "/admin/security-audit-events");
	for path in [AUDIT_SECURITY_EVENTS_PATH, "/admin/audit-events"] {
		assert_eq!(
			get(&app, path, None).await.0,
			StatusCode::UNAUTHORIZED,
			"{path}"
		);
	}
	let (status, body) = get(&app, AUDIT_SECURITY_EVENTS_PATH, Some(ADMIN)).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["page_size"], 100);
	// la consulta anterior quedó auditada y se ve en la siguiente
	let (_, again) = get(&app, AUDIT_SECURITY_EVENTS_PATH, Some(ADMIN)).await;
	assert_eq!(again["events"][0]["type"], "audit_queried");
	// la API de alertas y de bloqueos del contexto también está montada
	for path in [
		"/admin/alerts",
		"/admin/ip-blocks",
		"/admin/security-events",
	] {
		assert_eq!(
			get(&app, path, Some(ADMIN)).await.0,
			StatusCode::OK,
			"{path}"
		);
	}
}

// El descubrimiento SSF lo aporta audit-and-security (issuer y jwks_uri)
#[tokio::test(flavor = "multi_thread")]
async fn the_ssf_discovery_is_contributed_with_the_configured_issuer() {
	let audit = AuditSecurity::in_memory(&app_config(), &audit_config(&[]), ISSUER);
	let app = app(&audit).await;
	let (status, body) = get(&app, "/.well-known/ssf-configuration", None).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["issuer"], ISSUER);
	assert_eq!(body["jwks_uri"], format!("{ISSUER}/jwks.json"));
}

// Solo corren las tareas cuyas dependencias están configuradas, y todas se
// apagan
#[tokio::test(flavor = "multi_thread")]
async fn background_tasks_follow_the_configuration_and_shut_down() {
	let plain = AuditSecurity::in_memory(&app_config(), &audit_config(&[]), ISSUER);
	let background = plain.spawn_background();
	let names = background.task_names();
	assert!(!names.is_empty());
	assert!(names.iter().all(|name| !name.contains("webhook")));
	tokio::time::timeout(std::time::Duration::from_secs(5), background.shutdown())
		.await
		.expect("el apagado termina");
	let with_webhook = AuditSecurity::in_memory(
		&app_config(),
		&audit_config(&[
			("IDP_ALERT_WEBHOOK_URL", "https://hooks.yimall.co/alertas"),
			(
				"IDP_ALERT_WEBHOOK_SECRET",
				"secreto-hmac-del-operador-0123456789",
			),
		]),
		ISSUER,
	);
	let background = with_webhook.spawn_background();
	assert!(
		background
			.task_names()
			.iter()
			.any(|name| name.contains("webhook"))
	);
	tokio::time::timeout(std::time::Duration::from_secs(5), background.shutdown())
		.await
		.expect("el apagado termina");
}
