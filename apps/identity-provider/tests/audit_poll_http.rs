//! Entrega poll de SETs (US-020, FR-037, FR-061, FR-062, FR-068, BR-017,
//! BR-020, decisión 15) sobre el router propio con almacenamiento en
//! memoria: autenticación antes del cuerpo, límites de `maxEvents`, acuse
//! idempotente, `setErrs`, caducidad a los 7 días y errores coherentes.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::TransmitterMetadata;
use identity_provider::audit_and_security::application::ports::{
	AuditActor, StreamAuditEvent, StreamAuditKind,
};
use identity_provider::audit_and_security::domain::{
	ClientId, Jti, PendingSet, SecurityEventToken, SetDiscardReason, SetEnvelope, SetState,
	SignalType, Subject,
};
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::audit_and_security::infrastructure::memory::{
	ManualClock, RecordingAuditTrail,
};
use identity_provider::audit_and_security::interface::http::build_router;
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const T0: i64 = 1_800_000_000;
/// 7 días (FR-062), escrito aparte para no depender de la constante.
const SEVEN_DAYS: i64 = 7 * 24 * 3600;
const FLETES_TOKEN: &str = "token-fletes-0123456789";
const RUTAS_TOKEN: &str = "token-rutas-0123456789";
const POLL_STREAM: &str =
	r#"{"delivery":{"method":"poll"},"events_requested":["session-revoked"]}"#;
const PUSH_STREAM: &str = r#"{"delivery":{"method":"push","endpoint_url":"https://fletes.co/ssf"},"events_requested":["session-revoked"]}"#;

struct Api {
	adapters: AuditAdapters,
	router: Router,
	clock: Arc<ManualClock>,
	audit: Arc<RecordingAuditTrail>,
}

fn api() -> Api {
	let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
	let audit = Arc::new(RecordingAuditTrail::new());
	let adapters = AuditAdapters::in_memory()
		.with_clock(clock.clone())
		.with_stream_audit(audit.clone())
		.with_transmitter(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json",
		))
		.with_ssf_clients(vec![
			(
				FLETES_TOKEN.to_owned(),
				ClientId::parse("app-fletes").unwrap(),
			),
			(
				RUTAS_TOKEN.to_owned(),
				ClientId::parse("app-rutas").unwrap(),
			),
		]);
	let router = build_router(adapters.http_state());
	Api {
		adapters,
		router,
		clock,
		audit,
	}
}

struct Reply {
	status: StatusCode,
	headers: HeaderMap,
	body: Value,
}

impl Api {
	async fn send(
		&self,
		method: Method,
		uri: &str,
		authorization: Option<&str>,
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
					.expect("request"),
			)
			.await
			.expect("response");
		let status = response.status();
		let headers = response.headers().clone();
		let bytes = response
			.into_body()
			.collect()
			.await
			.expect("body")
			.to_bytes();
		Reply {
			status,
			headers,
			body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
		}
	}

	async fn as_client(&self, token: &str, method: Method, uri: &str, body: Option<&str>) -> Reply {
		self.send(method, uri, Some(&format!("Bearer {token}")), body)
			.await
	}

	async fn create_stream(&self, token: &str, body: &str) {
		let reply = self
			.as_client(token, Method::POST, "/ssf/stream", Some(body))
			.await;
		assert_eq!(reply.status, StatusCode::CREATED);
	}

	async fn poll(&self, body: &str) -> Reply {
		self.as_client(FLETES_TOKEN, Method::POST, "/ssf/poll", Some(body))
			.await
	}

	/// Guarda un SET generado en `at`, firmado o no.
	async fn put(&self, jti: &str, client: &str, at: i64, signed: bool) {
		let token = SecurityEventToken::signal(
			SetEnvelope {
				issuer: "https://idp.yimall.co",
				jti: Jti::parse(jti).unwrap(),
				audience: ClientId::parse(client).unwrap(),
				issued_at: Timestamp::from_epoch_secs(at),
			},
			SignalType::SessionRevoked,
			&Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
			Timestamp::from_epoch_secs(at),
			&[],
		)
		.unwrap();
		let mut set = PendingSet::issue(&token, Timestamp::from_epoch_secs(at));
		if signed {
			set.attach_signature(format!("jws.{jti}.sig")).unwrap();
		}
		let mut tx = self.adapters.unit_of_work.begin().await.unwrap();
		tx.pending_sets().insert(&set).await.unwrap();
		tx.commit().await.unwrap();
	}

	async fn state_of(&self, jti: &str) -> PendingSet {
		self.adapters
			.pending_set_store
			.find(&Jti::parse(jti).unwrap())
			.await
			.unwrap()
			.unwrap()
	}

	fn events(&self) -> Vec<StreamAuditEvent> {
		self.audit.events()
	}

	fn kinds(&self, kind: StreamAuditKind) -> Vec<StreamAuditEvent> {
		self.events()
			.into_iter()
			.filter(|event| event.kind == kind)
			.collect()
	}
}

fn sets_of(reply: &Reply) -> Vec<String> {
	reply.body["sets"]
		.as_object()
		.expect("sets")
		.keys()
		.cloned()
		.collect()
}

// FR-037: sin credencial válida es 401 aunque el cuerpo esté mal formado (la
// autenticación va antes que la validación) y sin efectos
#[tokio::test]
async fn fr037_authentication_precedes_body_validation() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("j1", "app-fletes", T0, true).await;
	for authorization in [None, Some("Bearer desconocido"), Some("Basic abc")] {
		let reply = api
			.send(
				Method::POST,
				"/ssf/poll",
				authorization,
				Some("esto no es json"),
			)
			.await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{authorization:?}");
		assert_eq!(reply.body["error"], "unauthenticated");
		assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	}
	// con credencial válida el mismo cuerpo es 400
	let reply = api.poll("esto no es json").await;
	assert_eq!(reply.status, StatusCode::BAD_REQUEST);
	assert_eq!(reply.body["error"], "invalid_request");
	// nada se consumió
	assert_eq!(api.state_of("j1").await.state(), SetState::Pending);
}

// Errores coherentes: sin stream 404, stream push 409, stream pausado 409
#[tokio::test]
async fn polling_without_a_poll_stream_is_rejected_coherently() {
	let api = api();
	let reply = api.poll("{}").await;
	assert_eq!(reply.status, StatusCode::NOT_FOUND);
	assert_eq!(reply.body["error"], "not_found");

	api.create_stream(FLETES_TOKEN, PUSH_STREAM).await;
	let reply = api.poll("{}").await;
	assert_eq!(reply.status, StatusCode::CONFLICT);
	assert_eq!(reply.body["error"], "stream_not_poll");
	assert!(reply.body["error_description"].is_string());

	api.create_stream(RUTAS_TOKEN, POLL_STREAM).await;
	let reply = api
		.as_client(
			RUTAS_TOKEN,
			Method::POST,
			"/ssf/status",
			Some(r#"{"status":"paused"}"#),
		)
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	let reply = api
		.as_client(RUTAS_TOKEN, Method::POST, "/ssf/poll", Some("{}"))
		.await;
	assert_eq!(reply.status, StatusCode::CONFLICT);
	assert_eq!(reply.body["error"], "stream_not_enabled");
}

// FR-061: devuelve los pendientes firmados del cliente, del más antiguo,
// con `no-store`; ni los sin firmar ni los de otro cliente
#[tokio::test]
async fn fr061_returns_the_signed_pending_sets_of_the_client_oldest_first() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("b-nuevo", "app-fletes", T0 - 10, true).await;
	api.put("a-viejo", "app-fletes", T0 - 100, true).await;
	api.put("sin-firma", "app-fletes", T0 - 50, false).await;
	api.put("ajeno", "app-rutas", T0 - 60, true).await;
	let reply = api.poll("{}").await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		reply.body,
		json!({
			"sets": {"a-viejo": "jws.a-viejo.sig", "b-nuevo": "jws.b-nuevo.sig"},
			"moreAvailable": false
		})
	);
	// el cuerpo vacío equivale a `{}`
	let empty = api
		.as_client(FLETES_TOKEN, Method::POST, "/ssf/poll", None)
		.await;
	assert_eq!(empty.status, StatusCode::OK);
	assert_eq!(sets_of(&empty).len(), 2);
	// leer no consume: solo el acuse
	assert_eq!(api.state_of("a-viejo").await.state(), SetState::Pending);
}

// Decisión 15: maxEvents por omisión 100, tope 1000, 0 = solo acuses
#[tokio::test]
async fn decision15_max_events_default_cap_and_zero() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	for n in 0..1002 {
		api.put(&format!("j{n:04}"), "app-fletes", T0 - 5000 + n, true)
			.await;
	}
	let reply = api.poll("{}").await;
	assert_eq!(sets_of(&reply).len(), 100);
	assert_eq!(reply.body["moreAvailable"], true);
	let reply = api.poll(r#"{"maxEvents": 5}"#).await;
	assert_eq!(
		sets_of(&reply),
		["j0000", "j0001", "j0002", "j0003", "j0004"]
	);
	assert_eq!(reply.body["moreAvailable"], true);
	// más que el tope se recorta a 1000
	let reply = api.poll(r#"{"maxEvents": 100000}"#).await;
	assert_eq!(sets_of(&reply).len(), 1000);
	assert_eq!(reply.body["moreAvailable"], true);
	let reply = api.poll(r#"{"maxEvents": 1000}"#).await;
	assert_eq!(sets_of(&reply).len(), 1000);
	// 0: solo acuses, sin SETs; avisa de que hay más
	let reply = api.poll(r#"{"maxEvents": 0}"#).await;
	assert_eq!(reply.body, json!({"sets": {}, "moreAvailable": true}));
}

#[tokio::test]
async fn more_available_is_false_when_everything_fits_exactly() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("j1", "app-fletes", T0, true).await;
	api.put("j2", "app-fletes", T0, true).await;
	let reply = api.poll(r#"{"maxEvents": 2}"#).await;
	assert_eq!(sets_of(&reply).len(), 2);
	assert_eq!(reply.body["moreAvailable"], false);
	let reply = api.poll(r#"{"maxEvents": 0}"#).await;
	assert_eq!(reply.body["moreAvailable"], true);
}

// Tipos inválidos: 400 sin efectos
#[tokio::test]
async fn invalid_bodies_are_400_and_change_nothing() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("j1", "app-fletes", T0, true).await;
	for body in [
		"[]",
		"3",
		r#"{"maxEvents": -1}"#,
		r#"{"maxEvents": "10"}"#,
		r#"{"maxEvents": 1.5}"#,
		r#"{"returnImmediately": "no"}"#,
		r#"{"ack": "j1"}"#,
		r#"{"ack": [1]}"#,
		r#"{"setErrs": []}"#,
		r#"{"setErrs": {"j1": "mal"}}"#,
	] {
		let reply = api.poll(body).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
		assert_eq!(reply.body["error"], "invalid_request", "{body}");
	}
	assert_eq!(api.state_of("j1").await.state(), SetState::Pending);
	assert!(api.events().iter().all(|event| event.jti.is_none()));
}

// Decisión 15: returnImmediately se acepta y se ignora (sin long-polling)
#[tokio::test]
async fn decision15_return_immediately_is_accepted_and_ignored() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	for body in [
		r#"{"returnImmediately": false}"#,
		r#"{"returnImmediately": true}"#,
	] {
		let reply = tokio::time::timeout(std::time::Duration::from_secs(2), api.poll(body))
			.await
			.expect("responde de inmediato");
		assert_eq!(reply.status, StatusCode::OK);
		assert_eq!(reply.body, json!({"sets": {}, "moreAvailable": false}));
	}
}

// FR-061, FR-068: el acuse deja de devolver el SET y se audita con su actor
#[tokio::test]
async fn fr061_fr068_an_ack_stops_returning_the_set_and_is_audited() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("j1", "app-fletes", T0 - 2, true).await;
	api.put("j2", "app-fletes", T0 - 1, true).await;
	api.clock.advance_secs(30);
	let reply = api.poll(r#"{"ack": ["j1"]}"#).await;
	assert_eq!(
		reply.body,
		json!({"sets": {"j2": "jws.j2.sig"}, "moreAvailable": false})
	);
	let set = api.state_of("j1").await;
	assert_eq!(set.state(), SetState::Delivered);
	assert_eq!(set.resolved_at().unwrap().epoch_secs(), T0 + 30);
	let acked = api.kinds(StreamAuditKind::SetPollAcknowledged);
	assert_eq!(acked.len(), 1);
	assert_eq!(acked[0].jti.as_deref(), Some("j1"));
	assert_eq!(acked[0].client_id.as_str(), "app-fletes");
	assert_eq!(
		acked[0].actor,
		AuditActor::Client(ClientId::parse("app-fletes").unwrap())
	);
	assert_eq!(acked[0].at.epoch_secs(), T0 + 30);
	// idempotente: repetir el acuse no cambia nada ni se audita otra vez
	let again = api.poll(r#"{"ack": ["j1", "j1"]}"#).await;
	assert_eq!(again.status, StatusCode::OK);
	assert_eq!(again.body["sets"], json!({"j2": "jws.j2.sig"}));
	assert_eq!(api.kinds(StreamAuditKind::SetPollAcknowledged).len(), 1);
	assert_eq!(
		api.state_of("j1").await.resolved_at().unwrap().epoch_secs(),
		T0 + 30
	);
}

// El acuse de un jti ajeno, desconocido o malformado se ignora y la
// respuesta no revela cuál es cuál
#[tokio::test]
async fn an_ack_of_a_foreign_unknown_or_unsigned_set_is_ignored_without_leaking() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("propio", "app-fletes", T0, true).await;
	api.put("ajeno", "app-rutas", T0, true).await;
	api.put("sin-firma", "app-fletes", T0, false).await;
	let foreign = api.poll(r#"{"ack": ["ajeno"]}"#).await;
	let unknown = api.poll(r#"{"ack": ["no-existe"]}"#).await;
	let malformed = api.poll(r#"{"ack": ["con espacio", ""]}"#).await;
	let unsigned = api.poll(r#"{"ack": ["sin-firma"]}"#).await;
	for reply in [&foreign, &unknown, &malformed, &unsigned] {
		assert_eq!(reply.status, StatusCode::OK);
		assert_eq!(reply.body, foreign.body);
	}
	assert_eq!(api.state_of("ajeno").await.state(), SetState::Pending);
	assert_eq!(api.state_of("sin-firma").await.state(), SetState::Pending);
	assert!(api.kinds(StreamAuditKind::SetPollAcknowledged).is_empty());
}

// RFC 8936: setErrs se acepta, audita solo el jti y no reenvía ese SET en la
// respuesta; los ajenos o desconocidos se ignoran
#[tokio::test]
async fn set_errs_are_audited_without_copying_the_description() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.put("j1", "app-fletes", T0 - 2, true).await;
	api.put("j2", "app-fletes", T0 - 1, true).await;
	api.put("ajeno", "app-rutas", T0, true).await;
	let secret = "texto-libre-con-un-dato-que-no-debe-copiarse";
	let body = format!(
		r#"{{"setErrs": {{"j1": {{"err": "invalid_key", "description": "{secret}"}}, "ajeno": {{"err": "x", "description": "y"}}, "nada": {{}}}}}}"#
	);
	let reply = api.poll(&body).await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body["sets"], json!({"j2": "jws.j2.sig"}));
	let errors = api.kinds(StreamAuditKind::SetReceiverError);
	assert_eq!(errors.len(), 1);
	assert_eq!(errors[0].jti.as_deref(), Some("j1"));
	assert!(!format!("{:?}", api.events()).contains(secret));
	// no cambia el estado: sigue pendiente y sin reentrega forzada
	assert_eq!(api.state_of("j1").await.state(), SetState::Pending);
}

// FR-062: a los 7 días exactos el barrido descarta y audita; 1 s antes no
#[tokio::test]
async fn fr062_unacknowledged_poll_sets_are_discarded_at_seven_days_and_audited() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	api.create_stream(RUTAS_TOKEN, PUSH_STREAM).await;
	api.put("poll", "app-fletes", T0, true).await;
	api.put("push", "app-rutas", T0, true).await;
	api.put("sin-firma", "app-fletes", T0, false).await;
	let sweep = api.adapters.expire_poll_sets();
	api.clock
		.set(Timestamp::from_epoch_secs(T0 + SEVEN_DAYS - 1));
	assert_eq!(sweep.run_once().await.unwrap(), 0);
	assert_eq!(api.state_of("poll").await.state(), SetState::Pending);
	let reply = api.poll("{}").await;
	assert_eq!(sets_of(&reply), ["poll"]);

	api.clock.set(Timestamp::from_epoch_secs(T0 + SEVEN_DAYS));
	// aun sin barrer, el poll no devuelve un SET vencido
	let reply = api.poll("{}").await;
	assert!(sets_of(&reply).is_empty());
	assert_eq!(sweep.run_once().await.unwrap(), 1);
	let set = api.state_of("poll").await;
	assert_eq!(set.state(), SetState::Discarded);
	assert_eq!(
		set.discard_reason(),
		Some(SetDiscardReason::PollWindowElapsed)
	);
	let discarded = api.kinds(StreamAuditKind::SetDiscardedPollWindow);
	assert_eq!(discarded.len(), 1);
	assert_eq!(discarded[0].jti.as_deref(), Some("poll"));
	assert_eq!(discarded[0].at.epoch_secs(), T0 + SEVEN_DAYS);
	// el SET de un stream push y el no firmado no los toca este barrido
	assert_eq!(api.state_of("push").await.state(), SetState::Pending);
	assert_eq!(api.state_of("sin-firma").await.state(), SetState::Pending);
	// idempotente
	assert_eq!(sweep.run_once().await.unwrap(), 0);
	assert_eq!(api.kinds(StreamAuditKind::SetDiscardedPollWindow).len(), 1);
	// un acuse tardío de un SET descartado se ignora
	api.poll(r#"{"ack": ["poll"]}"#).await;
	assert_eq!(api.state_of("poll").await.state(), SetState::Discarded);
	assert!(api.kinds(StreamAuditKind::SetPollAcknowledged).is_empty());
}

#[tokio::test]
async fn poll_errors_do_not_echo_tokens_or_bodies() {
	let api = api();
	api.create_stream(FLETES_TOKEN, POLL_STREAM).await;
	let reply = api
		.poll(r#"{"maxEvents": "valor-secreto-abc", "ack": ["j-secreto"]}"#)
		.await;
	assert_eq!(reply.status, StatusCode::BAD_REQUEST);
	let text = reply.body.to_string();
	assert!(!text.contains("valor-secreto-abc"));
	assert!(!text.contains(FLETES_TOKEN));
}
