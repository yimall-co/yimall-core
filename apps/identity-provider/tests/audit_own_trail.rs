//! US-022: auditoría propia de `audit-and-security` (FR-068, FR-069, FR-085,
//! FR-086, BR-019, BR-026, NFR-005) con los casos de uso **reales** sobre el
//! router propio y almacenamiento en memoria: cada hecho de la lista de
//! FR-068 deja su evento, la consulta filtra y pagina, y cada consulta se
//! audita.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::ports::{
	AuditEventLog, Clock, WebhookSendError, WebhookSender,
};
use identity_provider::audit_and_security::application::{
	ClientLifecycleTypes, DetectionRules, TransmitterMetadata,
};
use identity_provider::audit_and_security::domain::{
	AuditEvent, AuditEventKind, ClientId, Jti, OperationalFailureKind, OriginContext, PendingSet,
	SecurityEventToken, SetEnvelope, SignalType, Subject,
};
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::audit_and_security::infrastructure::memory::ManualClock;
use identity_provider::audit_and_security::interface::http::build_router;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;

const T0: i64 = 1_800_000_000;
const HOUR: i64 = 3_600;
const ADMIN_TOKEN: &str = "token-de-administracion-0123456789";
const FLETES_TOKEN: &str = "token-fletes-0123456789";
const WEBHOOK_SECRET: &str = "secreto-hmac-del-operador-0123456789";
const IP: &str = "203.0.113.7";
const PUSH_BODY: &str = r#"{"delivery":{"method":"push","endpoint_url":"https://fletes.co/ssf-privado"},"events_requested":["session-revoked"]}"#;
const POLL_BODY: &str = r#"{"delivery":{"method":"poll"},"events_requested":["session-revoked"]}"#;

fn at(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

/// Webhook guionado: contesta con los resultados en orden y anota cuerpos.
struct ScriptedWebhook {
	results: Mutex<Vec<Result<(), WebhookSendError>>>,
	bodies: Mutex<Vec<String>>,
}

#[async_trait]
impl WebhookSender for ScriptedWebhook {
	async fn send(&self, body: &str, _timestamp: Timestamp) -> Result<(), WebhookSendError> {
		self.bodies.lock().unwrap().push(body.to_owned());
		let mut results = self.results.lock().unwrap();
		if results.is_empty() {
			Ok(())
		} else {
			results.remove(0)
		}
	}
}

struct Api {
	adapters: AuditAdapters,
	clock: Arc<ManualClock>,
	router: Router,
	webhook: Arc<ScriptedWebhook>,
}

fn api_with(webhook_results: Vec<Result<(), WebhookSendError>>) -> Api {
	let clock = Arc::new(ManualClock::new(at(T0)));
	let webhook = Arc::new(ScriptedWebhook {
		results: Mutex::new(webhook_results),
		bodies: Mutex::default(),
	});
	let adapters = AuditAdapters::in_memory()
		.with_admin_token(Some(ADMIN_TOKEN))
		.with_clock(clock.clone() as Arc<dyn Clock>)
		.with_detection_rules(
			DetectionRules::new(
				["login_failed"],
				Vec::<&str>::new(),
				Vec::<(&str, OperationalFailureKind)>::new(),
			)
			.unwrap(),
		)
		.with_webhook_sender(webhook.clone())
		.with_transmitter(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json",
		))
		.with_ssf_clients(vec![(
			FLETES_TOKEN.to_owned(),
			ClientId::parse("app-fletes").unwrap(),
		)]);
	let router = build_router(adapters.http_state());
	Api {
		adapters,
		clock,
		router,
		webhook,
	}
}

fn api() -> Api {
	api_with(Vec::new())
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	body: Value,
	raw: String,
}

impl Api {
	async fn send(
		&self,
		method: Method,
		uri: &str,
		authorization: Option<String>,
		body: Option<&str>,
	) -> Reply {
		let mut request = Request::builder().method(method).uri(uri);
		if let Some(value) = authorization {
			request = request.header(header::AUTHORIZATION, value);
		}
		let response = self
			.router
			.clone()
			.oneshot(
				request
					.body(body.map_or_else(Body::empty, |text| Body::from(text.to_owned())))
					.unwrap(),
			)
			.await
			.unwrap();
		let status = response.status();
		let headers = response.headers().clone();
		let bytes = response.into_body().collect().await.unwrap().to_bytes();
		Reply {
			status,
			headers,
			body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
			raw: String::from_utf8_lossy(&bytes).into_owned(),
		}
	}

	async fn admin(&self, method: Method, uri: &str) -> Reply {
		self.send(method, uri, Some(format!("Bearer {ADMIN_TOKEN}")), None)
			.await
	}

	async fn fletes(&self, method: Method, uri: &str, body: Option<&str>) -> Reply {
		self.send(method, uri, Some(format!("Bearer {FLETES_TOKEN}")), body)
			.await
	}

	/// Los eventos de la auditoría **sin pasar por la API** (no cuenta como
	/// consulta), del más reciente al más antiguo.
	async fn trail(&self) -> Vec<AuditEvent> {
		self.adapters
			.audit_queries
			.search(&Default::default(), 1)
			.await
			.unwrap()
			.events
	}

	/// Del más antiguo al más reciente.
	async fn chronological(&self) -> Vec<AuditEvent> {
		let mut events = self.trail().await;
		events.reverse();
		events
	}

	/// 50 fallos de inicio de sesión desde `IP` contra 20 cuentas.
	async fn trigger_detection(&self) {
		let subscriber = self
			.adapters
			.central_copy_subscriber(OriginContext::Authentication);
		for n in 0..50_u32 {
			subscriber.ingest(&login_failed(n, T0)).await.unwrap();
		}
	}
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

fn notice(event_type: &str, client: &str) -> OutboxMessage {
	OutboxMessage::from_new(
		2,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: event_type.to_owned(),
			aggregate_type: "client".to_owned(),
			aggregate_id: client.to_owned(),
			payload: json!({"client_id": client}),
			occurred_at: at(T0),
		},
	)
}

/// Guarda un SET firmado de `app-fletes` generado en `generated`.
async fn put_signed_set(api: &Api, jti: &str, generated: i64) {
	let token = SecurityEventToken::signal(
		SetEnvelope {
			issuer: "https://idp.yimall.co",
			jti: Jti::parse(jti).unwrap(),
			audience: ClientId::parse("app-fletes").unwrap(),
			issued_at: at(generated),
		},
		SignalType::SessionRevoked,
		&Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
		at(generated),
		&[],
	)
	.unwrap();
	let mut set = PendingSet::issue(&token, at(generated));
	set.attach_signature(format!("jws.{jti}.sig")).unwrap();
	let mut tx = api.adapters.unit_of_work.begin().await.unwrap();
	tx.pending_sets().insert(&set).await.unwrap();
	tx.commit().await.unwrap();
}

// ---- FR-068: cada hecho deja su evento -------------------------------------------

// «alerta creada» e «IP bloqueada automáticamente»: sin actor, con el id de
// la alerta y la IP
#[tokio::test]
async fn an_alert_and_its_automatic_block_leave_their_events() {
	let api = api();
	api.trigger_detection().await;
	let events = api.chronological().await;
	assert_eq!(
		events.iter().map(|e| e.kind().as_str()).collect::<Vec<_>>(),
		["alert_created", "ip_blocked"]
	);
	let alerts = api
		.adapters
		.alert_queries
		.search(&Default::default(), 1)
		.await
		.unwrap()
		.alerts;
	let alert_id = alerts[0].id().as_str();
	assert_eq!(events[0].alert_id().unwrap().as_str(), alert_id);
	assert_eq!(events[1].ip().unwrap().to_string(), IP);
	assert_eq!(events[1].alert_id().unwrap().as_str(), alert_id);
	assert!(
		events
			.iter()
			.all(|e| e.actor().is_none() && e.at() == at(T0))
	);
}

// «envío al webhook fallido / confirmado»: tras cada intento, con el id de
// la alerta y sin cuerpo ni secreto
#[tokio::test]
async fn each_webhook_attempt_leaves_a_failed_or_confirmed_event() {
	let api = api_with(vec![Err(WebhookSendError::Rejected), Ok(())]);
	api.trigger_detection().await;
	let deliver = api.adapters.deliver_pending_webhooks().unwrap();
	api.clock.set(at(T0 + 10));
	assert_eq!(deliver.run_once(10).await.unwrap().failed, 1);
	api.clock.set(at(T0 + 20));
	assert_eq!(deliver.run_once(10).await.unwrap().confirmed, 1);
	let events = api.chronological().await;
	let kinds: Vec<_> = events.iter().map(|e| e.kind().as_str()).collect();
	assert_eq!(
		kinds,
		[
			"alert_created",
			"ip_blocked",
			"webhook_failed",
			"webhook_confirmed"
		]
	);
	assert_eq!(events[2].at(), at(T0 + 10));
	assert_eq!(events[3].at(), at(T0 + 20));
	assert_eq!(events[2].alert_id(), events[0].alert_id());
	assert!(events[2].actor().is_none());
	assert_eq!(api.webhook.bodies.lock().unwrap().len(), 2);
}

// «IP desbloqueada por el administrador»: el actor es el administrador
#[tokio::test]
async fn an_unblock_by_the_administrator_names_the_actor() {
	let api = api();
	api.trigger_detection().await;
	let reply = api
		.admin(Method::POST, &format!("/admin/ip-blocks/{IP}/unblock"))
		.await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	let events = api.trail().await;
	assert_eq!(events[0].kind(), AuditEventKind::IpUnblocked);
	let actor = events[0].actor().expect("actor");
	assert_eq!(actor.kind_name(), "administrator");
	assert_eq!(events[0].ip().unwrap().to_string(), IP);
	// un desbloqueo que no encuentra bloqueo vigente no deja evento
	let before = api.trail().await.len();
	let again = api
		.admin(Method::POST, &format!("/admin/ip-blocks/{IP}/unblock"))
		.await;
	assert_eq!(again.status, StatusCode::NOT_FOUND);
	assert_eq!(api.trail().await.len(), before);
}

// «bloqueo expirado»: lo deja el cierre periódico, una sola vez, en el
// instante de la expiración
#[tokio::test]
async fn an_expired_block_leaves_one_event_at_its_expiry() {
	let api = api();
	api.trigger_detection().await;
	api.clock.set(at(T0 + HOUR - 1));
	let expire = api.adapters.expire_ip_blocks();
	assert_eq!(expire.run_once(10).await.unwrap(), 0);
	api.clock.set(at(T0 + HOUR + 30));
	assert_eq!(expire.run_once(10).await.unwrap(), 1);
	assert_eq!(expire.run_once(10).await.unwrap(), 0);
	let events = api.trail().await;
	assert_eq!(events[0].kind(), AuditEventKind::IpBlockExpired);
	assert_eq!(events[0].at(), at(T0 + HOUR));
	assert_eq!(
		events
			.iter()
			.filter(|e| e.kind() == AuditEventKind::IpBlockExpired)
			.count(),
		1
	);
}

// streams: creado, actualizado, pausado/reanudado (por cliente y por el
// contexto que avisa), verificado, deshabilitado por el administrador y
// eliminado, con su actor
#[tokio::test]
async fn every_stream_change_leaves_its_event_with_its_actor() {
	let api = api();
	assert_eq!(
		api.fletes(Method::POST, "/ssf/stream", Some(PUSH_BODY))
			.await
			.status,
		StatusCode::CREATED
	);
	api.fletes(Method::PATCH, "/ssf/stream", Some(POLL_BODY))
		.await;
	api.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"paused"}"#))
		.await;
	api.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"enabled"}"#))
		.await;
	let verify = api
		.fletes(Method::POST, "/ssf/verify", Some(r#"{"state":"abc"}"#))
		.await;
	assert_eq!(verify.status, StatusCode::NO_CONTENT);
	// el contexto que avisa: suspensión y reactivación del cliente
	let lifecycle = api
		.adapters
		.client_lifecycle_subscriber(ClientLifecycleTypes::new(
			["client_suspended"],
			["client_reactivated"],
			[],
			[],
		));
	lifecycle
		.apply(&notice("client_suspended", "app-fletes"))
		.await
		.unwrap();
	lifecycle
		.apply(&notice("client_reactivated", "app-fletes"))
		.await
		.unwrap();
	assert_eq!(
		api.admin(Method::POST, "/admin/streams/app-fletes/disable")
			.await
			.status,
		StatusCode::NO_CONTENT
	);
	assert_eq!(
		api.fletes(Method::DELETE, "/ssf/stream", None).await.status,
		StatusCode::NO_CONTENT
	);
	let events = api.chronological().await;
	let summary: Vec<(&str, Option<(&str, &str)>)> = events
		.iter()
		.map(|e| {
			(
				e.kind().as_str(),
				e.actor().map(|a| (a.kind_name(), a.value())),
			)
		})
		.collect();
	assert_eq!(
		summary,
		[
			("stream_created", Some(("client", "app-fletes"))),
			("stream_updated", Some(("client", "app-fletes"))),
			("stream_paused", Some(("client", "app-fletes"))),
			("stream_resumed", Some(("client", "app-fletes"))),
			("stream_verified", Some(("client", "app-fletes"))),
			("stream_paused", Some(("context", "client-registry"))),
			("stream_resumed", Some(("context", "client-registry"))),
			(
				"stream_disabled",
				Some(("administrator", "static-admin-token"))
			),
			("stream_deleted", Some(("client", "app-fletes"))),
		]
	);
	assert!(
		events
			.iter()
			.all(|e| e.client_id().map(ClientId::as_str) == Some("app-fletes"))
	);
}

// SET entregado (poll reconocido) y SET descartado a los 7 días: sin actor
// de servicio en el descarte y con el `jti`
#[tokio::test]
async fn a_poll_ack_and_the_seven_day_discard_leave_their_events() {
	let api = api();
	api.fletes(Method::POST, "/ssf/stream", Some(POLL_BODY))
		.await;
	put_signed_set(&api, "s-ack", T0).await;
	put_signed_set(&api, "s-old", T0).await;
	let reply = api
		.fletes(
			Method::POST,
			"/ssf/poll",
			Some(r#"{"ack":["s-ack"],"maxEvents":0}"#),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	api.clock.set(at(T0 + 7 * 24 * 3600));
	assert_eq!(api.adapters.expire_poll_sets().run_once().await.unwrap(), 1);
	let events = api.trail().await;
	let ack = events
		.iter()
		.find(|e| e.kind() == AuditEventKind::SetAcknowledged)
		.expect("acuse");
	assert_eq!(ack.jti().unwrap().as_str(), "s-ack");
	assert_eq!(ack.actor().unwrap().value(), "app-fletes");
	let discarded = events
		.iter()
		.find(|e| e.kind() == AuditEventKind::SetDiscardedPollWindow)
		.expect("descarte");
	assert_eq!(discarded.jti().unwrap().as_str(), "s-old");
	assert!(discarded.actor().is_none());
	assert_eq!(discarded.client_id().unwrap().as_str(), "app-fletes");
}

// ---- FR-069: sin secretos ni valores de tokens -------------------------------------

#[tokio::test]
async fn the_trail_carries_no_secrets_tokens_urls_or_bodies() {
	let api = api_with(vec![Ok(())]);
	api.trigger_detection().await;
	api.adapters
		.deliver_pending_webhooks()
		.unwrap()
		.run_once(10)
		.await
		.unwrap();
	api.fletes(Method::POST, "/ssf/stream", Some(PUSH_BODY))
		.await;
	api.fletes(
		Method::POST,
		"/ssf/verify",
		Some(r#"{"state":"estado-secreto-xyz"}"#),
	)
	.await;
	// una consulta con valores de filtro
	let listed = api
		.admin(
			Method::GET,
			"/admin/audit-events?client_id=app-fletes&ip=203.0.113.7",
		)
		.await;
	assert_eq!(listed.status, StatusCode::OK);
	let stored: Vec<Value> = api
		.trail()
		.await
		.iter()
		.map(|event| json!(format!("{event:?}")))
		.collect();
	let everything = format!(
		"{} {}",
		Value::Array(stored),
		api.admin(Method::GET, "/admin/audit-events").await.raw
	);
	for secret in [
		ADMIN_TOKEN,
		FLETES_TOKEN,
		WEBHOOK_SECRET,
		"ssf-privado",
		"estado-secreto-xyz",
		"jws.",
		"Bearer",
	] {
		assert!(!everything.contains(secret), "aparece {secret:?}");
	}
	// solo claves de identificadores y de tiempo en la API
	let reply = api.admin(Method::GET, "/admin/audit-events").await;
	let allowed = [
		"type",
		"occurred_at",
		"actor",
		"alert_id",
		"ip",
		"client_id",
		"jti",
	];
	for event in reply.body["events"].as_array().unwrap() {
		for key in event.as_object().unwrap().keys() {
			assert!(allowed.contains(&key.as_str()), "clave inesperada {key}");
		}
	}
}

// ---- FR-085, BR-026: consulta ---------------------------------------------------

async fn seed_stream_events(api: &Api) {
	for (kind, client, secs) in [
		(AuditEventKind::StreamCreated, "app-fletes", T0 + 10),
		(AuditEventKind::StreamUpdated, "app-fletes", T0 + 20),
		(AuditEventKind::StreamCreated, "app-rutas", T0 + 30),
	] {
		let event = AuditEvent::new(
			identity_provider::audit_and_security::domain::NewAuditEvent {
				client_id: Some(ClientId::parse(client).unwrap()),
				..identity_provider::audit_and_security::domain::NewAuditEvent::of(kind, at(secs))
			},
		)
		.unwrap();
		api.adapters.audit_log.append(&event).await.unwrap();
	}
	api.trigger_detection().await;
}

// FR-085: filtros por tipo y client_id, más reciente primero, con la forma
// de la API
#[tokio::test]
async fn the_administrator_filters_by_type_and_client_newest_first() {
	let api = api();
	seed_stream_events(&api).await;
	let reply = api
		.admin(
			Method::GET,
			"/admin/audit-events?client_id=app-fletes&type=stream_created",
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		reply.body,
		json!({
			"events": [{
				"type": "stream_created",
				"occurred_at": T0 + 10,
				"client_id": "app-fletes",
			}],
			"page": 1,
			"page_size": 100,
			"has_more": false,
		})
	);
	// sin filtros: todo, de más reciente a más antiguo
	let all = api.admin(Method::GET, "/admin/audit-events").await;
	let stamps: Vec<i64> = all.body["events"]
		.as_array()
		.unwrap()
		.iter()
		.map(|e| e["occurred_at"].as_i64().unwrap())
		.collect();
	assert!(stamps.windows(2).all(|w| w[0] >= w[1]), "{stamps:?}");
	// por IP y por rango
	let by_ip = api
		.admin(Method::GET, &format!("/admin/audit-events?ip={IP}"))
		.await;
	assert_eq!(by_ip.body["events"][0]["type"], "ip_blocked");
	assert_eq!(by_ip.body["events"][0]["ip"], IP);
	let by_range = api
		.admin(
			Method::GET,
			&format!(
				"/admin/audit-events?type=stream_created&from={}&to={}",
				"2027-01-15T08:00:35Z", "2027-01-15T08:00:35Z"
			),
		)
		.await;
	assert_eq!(by_range.status, StatusCode::OK);
	assert!(by_range.body["events"].as_array().unwrap().is_empty());
}

// FR-085: páginas de 100 con `?page=N` y `has_more`
#[tokio::test]
async fn pages_hold_one_hundred_events() {
	let api = api();
	for n in 0..150 {
		let event = AuditEvent::new(
			identity_provider::audit_and_security::domain::NewAuditEvent {
				client_id: Some(ClientId::parse("app-fletes").unwrap()),
				..identity_provider::audit_and_security::domain::NewAuditEvent::of(
					AuditEventKind::StreamUpdated,
					at(T0 + n),
				)
			},
		)
		.unwrap();
		api.adapters.audit_log.append(&event).await.unwrap();
	}
	let first = api
		.admin(Method::GET, "/admin/audit-events?type=stream_updated")
		.await;
	assert_eq!(first.body["events"].as_array().unwrap().len(), 100);
	assert_eq!(first.body["has_more"], true);
	let second = api
		.admin(
			Method::GET,
			"/admin/audit-events?type=stream_updated&page=2",
		)
		.await;
	assert_eq!(second.body["events"].as_array().unwrap().len(), 50);
	assert_eq!(second.body["has_more"], false);
	assert_eq!(second.body["page"], 2);
}

// FR-008: sin credencial no hay datos, ni auditoría de la consulta
#[tokio::test]
async fn authentication_precedes_everything_and_unauthenticated_calls_are_not_audited() {
	let api = api();
	seed_stream_events(&api).await;
	let before = api.trail().await.len();
	for authorization in [
		None,
		Some("Bearer otro".to_owned()),
		Some("Basic abc".to_owned()),
	] {
		let reply = api
			.send(
				Method::GET,
				"/admin/audit-events?from=ayer",
				authorization,
				None,
			)
			.await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
		assert_eq!(reply.body["error"], "unauthenticated");
		assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	}
	assert_eq!(api.trail().await.len(), before);
}

// FR-007 (mismo criterio): un filtro inválido es 400 por nombre de parámetro,
// sin repetir el valor y sin auditar (no hubo consulta)
#[tokio::test]
async fn an_invalid_filter_is_a_400_and_is_not_audited() {
	let api = api();
	let before = api.trail().await.len();
	for (query, parameter) in [
		("type=nope", "type"),
		("client_id=", "client_id"),
		("ip=secreto-pii", "ip"),
		("from=ayer", "from"),
		("to=2026-02-30", "to"),
		("page=0", "page"),
	] {
		let reply = api
			.admin(Method::GET, &format!("/admin/audit-events?{query}"))
			.await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{query}");
		assert_eq!(reply.body["error"], "invalid_request");
		assert!(reply.raw.contains(parameter), "{query}");
		assert!(!reply.raw.contains("secreto-pii"));
	}
	assert_eq!(api.trail().await.len(), before);
}

// FR-086, BR-026: cada consulta deja un evento con el administrador como
// actor; la propia consulta no aparece en lo que devuelve; sin valores de
// filtro
#[tokio::test]
async fn every_query_is_audited_with_the_administrator_and_no_filter_values() {
	let api = api();
	seed_stream_events(&api).await;
	let first = api
		.admin(Method::GET, "/admin/audit-events?client_id=app-fletes")
		.await;
	assert!(
		first.body["events"]
			.as_array()
			.unwrap()
			.iter()
			.all(|e| e["type"] != "audit_queried")
	);
	api.clock.advance_secs(5);
	let second = api
		.admin(Method::GET, "/admin/audit-events?type=audit_queried")
		.await;
	// la segunda ve la primera
	let seen = second.body["events"]
		.as_array()
		.unwrap()
		.iter()
		.find(|e| e["type"] == "audit_queried")
		.expect("la segunda consulta ve la primera");
	assert_eq!(seen["actor"]["type"], "administrator");
	assert_eq!(seen["occurred_at"], T0);
	let queries: Vec<AuditEvent> = api
		.trail()
		.await
		.into_iter()
		.filter(|e| e.kind() == AuditEventKind::AuditQueried)
		.collect();
	assert_eq!(queries.len(), 2);
	for query in &queries {
		assert!(query.client_id().is_none() && query.ip().is_none());
		assert_eq!(query.actor().unwrap().kind_name(), "administrator");
	}
	// también se audita la consulta del tipo `audit_queried`, y la de otras
	// listas no cuenta como consulta de esta auditoría
	let before = api.trail().await.len();
	api.admin(Method::GET, "/admin/alerts").await;
	api.admin(Method::GET, "/admin/security-events").await;
	assert_eq!(api.trail().await.len(), before);
}

struct FailingLog;

#[async_trait]
impl AuditEventLog for FailingLog {
	async fn append(&self, _event: &AuditEvent) -> Result<(), DomainError> {
		Err(DomainError::unavailable("auditoría caída"))
	}
}

// BR-026: si la consulta no se puede auditar, no se entrega nada (503)
#[tokio::test]
async fn a_query_that_cannot_be_audited_returns_nothing() {
	let mut api = api();
	seed_stream_events(&api).await;
	api.adapters.audit_log = Arc::new(FailingLog);
	api.router = build_router(api.adapters.http_state());
	let reply = api.admin(Method::GET, "/admin/audit-events").await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(reply.body["error"], "temporarily_unavailable");
	assert!(!reply.raw.contains("stream_created"));
	assert!(!reply.raw.contains("app-fletes"));
}

// Una auditoría caída no deshace un stream ya creado (post-commit, duda 6)
#[tokio::test]
async fn a_failing_trail_does_not_undo_a_confirmed_stream_operation() {
	let mut api = api();
	api.adapters.stream_audit = Arc::new(
		identity_provider::audit_and_security::application::AuditRecorder::new(Arc::new(
			FailingLog,
		)),
	);
	api.router = build_router(api.adapters.http_state());
	let created = api
		.fletes(Method::POST, "/ssf/stream", Some(PUSH_BODY))
		.await;
	assert_eq!(created.status, StatusCode::CREATED);
	assert_eq!(
		api.fletes(Method::GET, "/ssf/stream", None).await.status,
		StatusCode::OK
	);
}

// FR-068: un alta de alerta y su auditoría son atómicas: un fallo de commit
// no deja evento ni alerta
#[tokio::test]
async fn a_failed_commit_leaves_neither_alert_nor_audit_event() {
	use identity_provider::audit_and_security::infrastructure::memory::InMemoryStore;
	let store = InMemoryStore::new();
	let clock = Arc::new(ManualClock::new(at(T0)));
	let mut adapters = AuditAdapters::in_memory().with_clock(clock);
	adapters.unit_of_work = Arc::new(store.clone());
	adapters.alert_queries = Arc::new(store.clone());
	adapters.audit_queries = Arc::new(store.clone());
	let adapters = adapters.with_detection_rules(
		DetectionRules::new(
			["login_failed"],
			Vec::<&str>::new(),
			Vec::<(&str, OperationalFailureKind)>::new(),
		)
		.unwrap(),
	);
	let subscriber = adapters.central_copy_subscriber(OriginContext::Authentication);
	for n in 0..49_u32 {
		subscriber.ingest(&login_failed(n, T0)).await.unwrap();
	}
	store.fail_next_commit();
	assert!(subscriber.ingest(&login_failed(0, T0)).await.is_err());
	assert_eq!(store.alert_count(), 0);
	assert_eq!(store.audit_event_count(), 0);
	// el reintento crea la alerta y su auditoría juntas
	subscriber.ingest(&login_failed(0, T0)).await.unwrap();
	assert_eq!(store.alert_count(), 1);
	assert_eq!(store.audit_event_count(), 2);
}
