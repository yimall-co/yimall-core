//! T-03 sobre el router propio y adaptadores reales en memoria: bloqueos de
//! IP (US-009), capa «¿IP bloqueada?» con 429 (US-008) y webhook firmado
//! (US-007) contra un servidor local.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, Response, StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use hmac::{Hmac, KeyInit, Mac};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::DetectionRules;
use identity_provider::audit_and_security::application::ports::{
	BlockStatus, Clock, IpBlockQuery, WebhookSendError, WebhookSender,
};
use identity_provider::audit_and_security::domain::{
	ClientIp, IpBlock, IpBlockId, OperationalFailureKind, OriginContext,
};
use identity_provider::audit_and_security::infrastructure::memory::ManualClock;
use identity_provider::audit_and_security::infrastructure::{
	AuditAdapters, HttpWebhookSender, WebhookConfig, sign_webhook,
};
use identity_provider::audit_and_security::interface::http::{build_router, reject_blocked_ip};
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use sha2::Sha256;
use tower::ServiceExt;

const TOKEN: &str = "token-de-administracion-0123456789";
const IP: &str = "203.0.113.7";
const T0: i64 = 1_800_000_000;

fn at(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

struct Api {
	adapters: AuditAdapters,
	clock: Arc<ManualClock>,
	router: Router,
}

fn api() -> Api {
	let clock = Arc::new(ManualClock::new(at(T0)));
	let adapters = AuditAdapters::in_memory()
		.with_admin_token(Some(TOKEN))
		.with_clock(clock.clone());
	let router = build_router(adapters.http_state());
	Api {
		adapters,
		clock,
		router,
	}
}

async fn start_block(adapters: &AuditAdapters, n: u64, ip: &str, secs: i64) {
	use identity_provider::audit_and_security::domain::{
		Alert, AlertId, AlertSubject, DetectionType,
	};
	let alert = Alert::raise_threshold(
		AlertId::parse(&format!("00000000-0000-4000-8000-{n:012x}")).unwrap(),
		DetectionType::IpManyAccounts,
		AlertSubject::Ip(ClientIp::parse(ip).unwrap()),
		55,
		21,
		at(secs),
	)
	.unwrap();
	let block = IpBlock::start(
		IpBlockId::parse(&format!("00000000-0000-4000-8000-{:012x}", n + 0xb000)).unwrap(),
		ClientIp::parse(ip).unwrap(),
		alert.id().clone(),
		at(secs),
	);
	let mut tx = adapters.unit_of_work.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.ip_blocks().save(&block).await.unwrap();
	tx.commit().await.unwrap();
}

async fn send(
	router: &Router,
	method: Method,
	uri: &str,
	token: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
	let mut builder = Request::builder().method(method).uri(uri);
	if let Some(token) = token {
		builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	let response = router
		.clone()
		.oneshot(builder.body(Body::empty()).unwrap())
		.await
		.unwrap();
	read(response).await
}

async fn read(response: Response<Body>) -> (StatusCode, HeaderMap, Value) {
	let status = response.status();
	let headers = response.headers().clone();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	let body = if bytes.is_empty() {
		Value::Null
	} else {
		serde_json::from_slice(&bytes).unwrap_or(Value::Null)
	};
	(status, headers, body)
}

// FR-008: sin credencial válida no hay lectura ni desbloqueo
#[tokio::test]
async fn block_endpoints_require_the_administrator() {
	let api = api();
	start_block(&api.adapters, 1, IP, T0 - 10).await;
	for (method, uri) in [
		(Method::GET, "/admin/ip-blocks"),
		(Method::POST, "/admin/ip-blocks/203.0.113.7/unblock"),
	] {
		for token in [None, Some("otro-token")] {
			let (status, headers, body) = send(&api.router, method.clone(), uri, token).await;
			assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
			assert_eq!(body["error"], "unauthenticated");
			assert_eq!(headers[header::CACHE_CONTROL], "no-store");
		}
	}
	// la IP sigue bloqueada
	let (_, _, body) = send(&api.router, Method::GET, "/admin/ip-blocks", Some(TOKEN)).await;
	assert_eq!(body["blocks"].as_array().unwrap().len(), 1);
}

// FR-026: campos, orden y filtros
#[tokio::test]
async fn the_list_shows_every_field_newest_first_and_filters() {
	let api = api();
	start_block(&api.adapters, 1, IP, T0 - 7_200).await;
	start_block(&api.adapters, 2, "198.51.100.9", T0 - 60).await;
	let (status, headers, body) =
		send(&api.router, Method::GET, "/admin/ip-blocks", Some(TOKEN)).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		(body["page"].clone(), body["page_size"].clone()),
		(json!(1), json!(100))
	);
	assert_eq!(body["has_more"], false);
	let blocks = body["blocks"].as_array().unwrap();
	assert_eq!(blocks.len(), 2);
	assert_eq!(
		blocks[0],
		json!({
			"ip": "198.51.100.9",
			"alert_id": "00000000-0000-4000-8000-000000000002",
			"started_at": T0 - 60,
			"expires_at": T0 - 60 + 3_600,
		})
	);
	// el vencido sin cerrar llega ya con fin y causa `expired`
	assert_eq!(blocks[1]["ip"], IP);
	assert_eq!(blocks[1]["ended_at"], T0 - 7_200 + 3_600);
	assert_eq!(blocks[1]["end_cause"], "expired");
	for (query, expected) in [
		("status=active", vec!["198.51.100.9"]),
		("status=historical", vec![IP]),
		("ip=203.0.113.7", vec![IP]),
		("ip=%3A%3Affff%3A203.0.113.7", vec![IP]),
		("ip=198.51.100.9&status=historical", vec![]),
	] {
		let (status, _, body) = send(
			&api.router,
			Method::GET,
			&format!("/admin/ip-blocks?{query}"),
			Some(TOKEN),
		)
		.await;
		assert_eq!(status, StatusCode::OK, "{query}");
		let ips: Vec<_> = body["blocks"]
			.as_array()
			.unwrap()
			.iter()
			.map(|b| b["ip"].as_str().unwrap().to_owned())
			.collect();
		assert_eq!(ips, expected, "{query}");
	}
}

#[tokio::test]
async fn an_invalid_filter_is_a_400_naming_the_parameter_only() {
	let api = api();
	for (query, parameter) in [
		("status=todos", "status"),
		("ip=secreto-pii", "ip"),
		("page=0", "page"),
	] {
		let (status, _, body) = send(
			&api.router,
			Method::GET,
			&format!("/admin/ip-blocks?{query}"),
			Some(TOKEN),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
		assert_eq!(body["error"], "invalid_request");
		let text = body["error_description"].as_str().unwrap();
		assert!(text.contains(parameter));
		assert!(!text.contains("secreto-pii"));
	}
}

// FR-027: 204 si había bloqueo vigente; 404 `not_found` si no
#[tokio::test]
async fn unblocking_answers_204_then_404_and_frees_the_ip() {
	let api = api();
	start_block(&api.adapters, 1, IP, T0 - 10).await;
	start_block(&api.adapters, 2, "2001:db8::1", T0 - 10).await;
	let query = api.adapters.ip_block_query();
	assert!(matches!(
		query.is_blocked(&ClientIp::parse(IP).unwrap()).await,
		Ok(BlockStatus::Blocked { .. })
	));
	let (status, headers, body) = send(
		&api.router,
		Method::POST,
		"/admin/ip-blocks/203.0.113.7/unblock",
		Some(TOKEN),
	)
	.await;
	assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		query.is_blocked(&ClientIp::parse(IP).unwrap()).await,
		Ok(BlockStatus::NotBlocked)
	);
	let (status, _, body) = send(
		&api.router,
		Method::POST,
		"/admin/ip-blocks/203.0.113.7/unblock",
		Some(TOKEN),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["error"], "not_found");
	// una IPv6 también se desbloquea por la ruta
	let (status, _, _) = send(
		&api.router,
		Method::POST,
		"/admin/ip-blocks/2001:db8::1/unblock",
		Some(TOKEN),
	)
	.await;
	assert_eq!(status, StatusCode::NO_CONTENT);
	let (status, _, body) = send(
		&api.router,
		Method::POST,
		"/admin/ip-blocks/no-es-ip/unblock",
		Some(TOKEN),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["error"], "invalid_request");
	// el historial conserva el desbloqueo
	let (_, _, body) = send(
		&api.router,
		Method::GET,
		"/admin/ip-blocks?status=historical",
		Some(TOKEN),
	)
	.await;
	let first = &body["blocks"]
		.as_array()
		.unwrap()
		.iter()
		.find(|b| b["ip"] == IP)
		.unwrap()
		.clone();
	assert_eq!(first["end_cause"], "unblocked");
	assert_eq!(first["ended_at"], T0);
}

// ---------------------------------------------------------------- 429

fn protected(query: Arc<dyn IpBlockQuery>) -> Router {
	Router::new()
		.route("/token", get(|| async { "procesada" }))
		.layer(from_fn_with_state(query, reject_blocked_ip))
}

async fn call_from(router: &Router, peer: &str) -> (StatusCode, HeaderMap, String) {
	let mut request = Request::builder()
		.uri("/token")
		.body(Body::empty())
		.unwrap();
	let addr: SocketAddr = peer.parse().unwrap();
	request.extensions_mut().insert(ConnectInfo(addr));
	let response = router.clone().oneshot(request).await.unwrap();
	let status = response.status();
	let headers = response.headers().clone();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	(
		status,
		headers,
		String::from_utf8_lossy(&bytes).into_owned(),
	)
}

// FR-025, FR-028: bloqueada → 429 con `Retry-After` igual a los segundos
// restantes y sin procesar la petición; otra IP pasa; a la hora ya pasa
#[tokio::test]
async fn a_blocked_ip_gets_429_with_the_remaining_seconds() {
	let api = api();
	start_block(&api.adapters, 1, IP, T0).await;
	let router = protected(api.adapters.ip_block_query());
	let (status, headers, body) = call_from(&router, "203.0.113.7:5000").await;
	assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(headers[header::RETRY_AFTER], "3600");
	assert!(!body.contains("procesada"));
	// IPv4 mapeada en un socket IPv6
	let (status, _, _) = call_from(&router, "[::ffff:203.0.113.7]:5000").await;
	assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
	let (status, _, body) = call_from(&router, "198.51.100.9:5000").await;
	assert_eq!((status, body.as_str()), (StatusCode::OK, "procesada"));
	api.clock.set(at(T0 + 3_599));
	let (status, headers, _) = call_from(&router, "203.0.113.7:5000").await;
	assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(headers[header::RETRY_AFTER], "1");
	api.clock.set(at(T0 + 3_600));
	let (status, _, body) = call_from(&router, "203.0.113.7:5000").await;
	assert_eq!((status, body.as_str()), (StatusCode::OK, "procesada"));
}

struct Failing;

#[async_trait]
impl IpBlockQuery for Failing {
	async fn is_blocked(&self, _ip: &ClientIp) -> Result<BlockStatus, DomainError> {
		Err(DomainError::unavailable("caído"))
	}
}

struct Slow;

#[async_trait]
impl IpBlockQuery for Slow {
	async fn is_blocked(&self, _ip: &ClientIp) -> Result<BlockStatus, DomainError> {
		tokio::time::sleep(Duration::from_secs(30)).await;
		Ok(BlockStatus::Blocked {
			retry_after_secs: 60,
		})
	}
}

// FR-029: un error o más de 2 s de espera falla abierto
#[tokio::test]
async fn a_failing_or_slow_query_fails_open() {
	let failing = protected(Arc::new(Failing));
	let (status, _, body) = call_from(&failing, "203.0.113.7:5000").await;
	assert_eq!((status, body.as_str()), (StatusCode::OK, "procesada"));
	let slow = protected(Arc::new(Slow));
	let started = Instant::now();
	let (status, _, body) = call_from(&slow, "203.0.113.7:5000").await;
	assert_eq!((status, body.as_str()), (StatusCode::OK, "procesada"));
	let waited = started.elapsed();
	assert!(
		waited >= Duration::from_millis(1_900) && waited < Duration::from_secs(10),
		"{waited:?}"
	);
}

// sin ConnectInfo no hay IP que consultar: se atiende
#[tokio::test]
async fn without_a_peer_address_the_request_is_served() {
	let api = api();
	start_block(&api.adapters, 1, IP, T0).await;
	let router = protected(api.adapters.ip_block_query());
	let response = router
		.oneshot(
			Request::builder()
				.uri("/token")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::OK);
}

// ---------------------------------------------------------------- webhook

/// Servidor HTTP mínimo: responde con las `statuses` en orden (la última se
/// repite) y guarda cada solicitud cruda.
struct Receiver {
	url: String,
	requests: Arc<Mutex<Vec<String>>>,
}

fn receiver(statuses: Vec<u16>, delay: Duration) -> Receiver {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let url = format!("http://{}/hook", listener.local_addr().unwrap());
	let requests = Arc::new(Mutex::new(Vec::new()));
	let seen = requests.clone();
	std::thread::spawn(move || {
		for (index, stream) in listener.incoming().enumerate() {
			let Ok(mut stream) = stream else { return };
			let mut raw = Vec::new();
			let mut buffer = [0_u8; 4096];
			while let Ok(read) = stream.read(&mut buffer) {
				if read == 0 {
					break;
				}
				raw.extend_from_slice(&buffer[..read]);
				let text = String::from_utf8_lossy(&raw);
				if let Some(end) = text.find("\r\n\r\n") {
					let length = text
						.lines()
						.find_map(|l| {
							l.to_ascii_lowercase()
								.strip_prefix("content-length:")
								.map(|v| v.trim().parse::<usize>().unwrap_or(0))
						})
						.unwrap_or(0);
					if raw.len() >= end + 4 + length {
						break;
					}
				}
			}
			seen.lock()
				.unwrap()
				.push(String::from_utf8_lossy(&raw).into_owned());
			std::thread::sleep(delay);
			let status = statuses
				.get(index)
				.or(statuses.last())
				.copied()
				.unwrap_or(200);
			let location = if (300..400).contains(&status) {
				"Location: http://127.0.0.1:1/otro\r\n"
			} else {
				""
			};
			let _ = stream.write_all(
				format!(
					"HTTP/1.1 {status} X\r\n{location}Content-Length: 0\r\nConnection: close\r\n\r\n"
				)
				.as_bytes(),
			);
		}
	});
	Receiver { url, requests }
}

fn config(url: &str) -> WebhookConfig {
	WebhookConfig::new(url, "secreto-hmac-del-operador").unwrap()
}

fn hmac_hex(secret: &str, timestamp: i64, body: &str) -> String {
	let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
	mac.update(format!("{timestamp}.{body}").as_bytes());
	mac.finalize()
		.into_bytes()
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect()
}

fn header_of(raw: &str, name: &str) -> Option<String> {
	raw.lines().find_map(|line| {
		let (key, value) = line.split_once(':')?;
		key.eq_ignore_ascii_case(name)
			.then(|| value.trim().to_owned())
	})
}

// FR-019, FR-020: POST con firma HMAC-SHA256 hex de `<timestamp>.<cuerpo>`
#[tokio::test]
async fn the_post_carries_the_timestamp_and_the_signature_of_timestamp_dot_body() {
	let server = receiver(vec![200], Duration::ZERO);
	let sender = HttpWebhookSender::new(config(&server.url));
	let body = r#"{"id":"a","type":"ip_many_accounts"}"#;
	sender.send(body, at(T0)).await.unwrap();
	let raw = server.requests.lock().unwrap()[0].clone();
	assert!(raw.starts_with("POST /hook HTTP/1.1"), "{raw}");
	assert!(raw.ends_with(body));
	assert_eq!(
		header_of(&raw, "x-yimall-timestamp").as_deref(),
		Some("1800000000")
	);
	let expected = hmac_hex("secreto-hmac-del-operador", T0, body);
	assert_eq!(
		header_of(&raw, "x-yimall-signature"),
		Some(expected.clone())
	);
	assert_eq!(expected.len(), 64);
	assert_eq!(
		sign_webhook(b"secreto-hmac-del-operador", at(T0), body),
		expected
	);
	assert_eq!(
		header_of(&raw, "content-type").as_deref(),
		Some("application/json")
	);
	// otro instante o cuerpo cambia la firma
	assert_ne!(
		sign_webhook(b"secreto-hmac-del-operador", at(T0 + 1), body),
		expected
	);
}

// BR-021: solo un 2xx confirma; una redirección no se sigue
#[tokio::test]
async fn only_a_2xx_confirms() {
	for status in [201_u16, 204] {
		let server = receiver(vec![status], Duration::ZERO);
		let sender = HttpWebhookSender::new(config(&server.url));
		assert_eq!(sender.send("{}", at(T0)).await, Ok(()), "{status}");
	}
	for status in [199_u16, 301, 302, 400, 401, 500, 503] {
		let server = receiver(vec![status], Duration::ZERO);
		let sender = HttpWebhookSender::new(config(&server.url));
		let result = sender.send("{}", at(T0)).await;
		if status == 199 {
			// no es una respuesta final válida de HTTP/1.1; basta con que no confirme
			assert!(result.is_err(), "{status}");
		} else {
			assert_eq!(result, Err(WebhookSendError::Rejected), "{status}");
		}
	}
}

// FR-076: sin respuesta en el plazo es no confirmado; sin servidor, no
// alcanzable
#[tokio::test]
async fn a_silent_or_missing_server_is_not_confirmed() {
	let server = receiver(vec![200], Duration::from_secs(5));
	let sender = HttpWebhookSender::with_timeout(config(&server.url), Duration::from_millis(300));
	assert_eq!(
		sender.send("{}", at(T0)).await,
		Err(WebhookSendError::TimedOut)
	);
	let closed = TcpListener::bind("127.0.0.1:0").unwrap();
	let url = format!("http://{}/hook", closed.local_addr().unwrap());
	drop(closed);
	let sender = HttpWebhookSender::new(config(&url));
	assert_eq!(
		sender.send("{}", at(T0)).await,
		Err(WebhookSendError::Unreachable)
	);
}

#[test]
fn the_configuration_is_validated_and_never_printed() {
	assert!(WebhookConfig::new("https://hooks.example.test/a", "s").is_ok());
	for (url, secret) in [
		("no es una url", "s"),
		("ftp://hooks.example.test/a", "s"),
		("https://hooks.example.test/a", ""),
		("", "s"),
	] {
		assert!(WebhookConfig::new(url, secret).is_err(), "{url:?}");
	}
	let printed = format!("{:?}", config("https://hooks.example.test/a?token=abc"));
	assert!(!printed.contains("hooks.example.test"));
	assert!(!printed.contains("secreto-hmac"));
	assert!(!printed.contains("abc"));
	assert!(printed.contains("<redacted>"));
}

fn login_failed(n: u32, at_secs: i64) -> OutboxMessage {
	OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "login_failed".to_owned(),
			aggregate_type: "login".to_owned(),
			aggregate_id: "x".to_owned(),
			payload: json!({"sub": format!("00000000-0000-4000-8000-{:012x}", n % 20), "ip": IP}),
			occurred_at: at(at_secs),
		},
	)
}

fn webhook_adapters(url: &str, clock: Arc<ManualClock>) -> AuditAdapters {
	AuditAdapters::in_memory()
		.with_admin_token(Some(TOKEN))
		.with_clock(clock as Arc<dyn Clock>)
		.with_detection_rules(
			DetectionRules::new(
				["login_failed"],
				Vec::<&str>::new(),
				Vec::<(&str, OperationalFailureKind)>::new(),
			)
			.unwrap(),
		)
		.with_webhook(config(url))
}

// US-007 de extremo a extremo: detección → alerta + bloqueo + entrega →
// 500 → reintento a 1 s → 2xx; la alerta sigue en la API todo el tiempo
#[tokio::test]
async fn an_alert_reaches_the_webhook_with_retries_and_stays_in_the_api() {
	let server = receiver(vec![500, 200], Duration::ZERO);
	let clock = Arc::new(ManualClock::new(at(T0)));
	let adapters = webhook_adapters(&server.url, clock.clone());
	let subscriber = adapters.central_copy_subscriber(OriginContext::Authentication);
	for n in 0..50 {
		subscriber.ingest(&login_failed(n, T0)).await.unwrap();
	}
	let deliver = adapters
		.deliver_pending_webhooks()
		.expect("webhook configurado");
	let first = deliver.run_once(10).await.unwrap();
	assert_eq!((first.attempted, first.confirmed, first.failed), (1, 0, 1));
	// aún no toca el reintento
	assert_eq!(deliver.run_once(10).await.unwrap().attempted, 0);
	clock.advance_secs(1);
	let second = deliver.run_once(10).await.unwrap();
	assert_eq!(
		(second.attempted, second.confirmed, second.failed),
		(1, 1, 0)
	);
	clock.advance_secs(2_000);
	assert_eq!(deliver.run_once(10).await.unwrap().attempted, 0);
	let requests = server.requests.lock().unwrap().clone();
	assert_eq!(requests.len(), 2);
	let body_of = |raw: &String| raw.split("\r\n\r\n").nth(1).unwrap().to_owned();
	// mismo cuerpo, distinto instante firmado en cada intento
	assert_eq!(body_of(&requests[0]), body_of(&requests[1]));
	assert_eq!(
		header_of(&requests[0], "x-yimall-timestamp").as_deref(),
		Some("1800000000")
	);
	assert_eq!(
		header_of(&requests[1], "x-yimall-timestamp").as_deref(),
		Some("1800000001")
	);
	for raw in &requests {
		let stamp: i64 = header_of(raw, "x-yimall-timestamp")
			.unwrap()
			.parse()
			.unwrap();
		assert_eq!(
			header_of(raw, "x-yimall-signature").unwrap(),
			hmac_hex("secreto-hmac-del-operador", stamp, &body_of(raw))
		);
	}
	let body: Value = serde_json::from_str(&body_of(&requests[0])).unwrap();
	assert_eq!(body["type"], "ip_many_accounts");
	assert_eq!(body["subject"], json!({"ip": IP}));
	// FR-022: la alerta y el bloqueo siguen ahí
	let router = build_router(adapters.http_state());
	let (_, _, alerts) = send(&router, Method::GET, "/admin/alerts", Some(TOKEN)).await;
	assert_eq!(alerts["alerts"].as_array().unwrap().len(), 1);
	let (_, _, blocks) = send(
		&router,
		Method::GET,
		"/admin/ip-blocks?status=active",
		Some(TOKEN),
	)
	.await;
	assert_eq!(blocks["blocks"].as_array().unwrap().len(), 1);
}

// FR-021: sin límite de intentos y con tope de 5 min mientras no confirme
#[tokio::test]
async fn an_unconfirmed_alert_keeps_retrying_with_a_five_minute_cap() {
	let server = receiver(vec![503], Duration::ZERO);
	let clock = Arc::new(ManualClock::new(at(T0)));
	let adapters = webhook_adapters(&server.url, clock.clone());
	let subscriber = adapters.central_copy_subscriber(OriginContext::Authentication);
	for n in 0..50 {
		subscriber.ingest(&login_failed(n, T0)).await.unwrap();
	}
	let deliver = adapters.deliver_pending_webhooks().unwrap();
	let alerts = adapters
		.alert_queries
		.search(&Default::default(), 1)
		.await
		.unwrap()
		.alerts;
	let mut stamps = Vec::new();
	for _ in 0..12 {
		let report = deliver.run_once(10).await.unwrap();
		assert_eq!((report.attempted, report.failed), (1, 1));
		stamps.push(clock.now().epoch_secs());
		// salta al instante del siguiente intento, un segundo antes no toca
		let next = adapters
			.webhook_store
			.find(alerts[0].id())
			.await
			.unwrap()
			.unwrap()
			.next_attempt_at();
		clock.set(at(next.epoch_secs() - 1));
		assert_eq!(deliver.run_once(10).await.unwrap().attempted, 0);
		clock.set(next);
	}
	let gaps: Vec<_> = stamps.windows(2).map(|w| w[1] - w[0]).collect();
	assert_eq!(gaps, [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
}
