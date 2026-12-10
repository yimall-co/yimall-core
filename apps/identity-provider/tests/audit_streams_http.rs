//! API de streams SSF (US-011 a US-013, FR-036 a FR-048, FR-070, FR-071,
//! FR-083, BR-012, BR-013, BR-020, BR-027) sobre el router propio con
//! almacenamiento en memoria: autenticación del cliente y del administrador,
//! gestión del stream, estado, verificación y cabeceras.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::audit_and_security::application::TransmitterMetadata;
use identity_provider::audit_and_security::application::ports::{
	ClientAuthError, ClientAuthenticator, ClientEligibility, ClientIdentity, EligibilityError,
	SetSignError, SetSigner, StreamAuditEvent, StreamAuditKind,
};
use identity_provider::audit_and_security::domain::ClientId;
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::audit_and_security::infrastructure::memory::{
	RecordingAuditTrail, RecordingSetIssuer,
};
use identity_provider::audit_and_security::interface::http::build_router;
use identity_provider::shared_kernel::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

const ADMIN_TOKEN: &str = "token-de-administracion-0123456789";
const FLETES_TOKEN: &str = "token-fletes-0123456789";
const RUTAS_TOKEN: &str = "token-rutas-0123456789";
const PUSH: &str = "urn:ietf:rfc:8935";
const POLL: &str = "urn:ietf:rfc:8936";
const SESSION_REVOKED: &str = "https://schemas.openid.net/secevent/caep/event-type/session-revoked";
const ACCOUNT_DISABLED: &str =
	"https://schemas.openid.net/secevent/risc/event-type/account-disabled";

/// Para probar 403 por scope, 503 y clientes no elegibles: el valor del
/// token decide.
struct ScriptedAuth;

#[async_trait]
impl ClientAuthenticator for ScriptedAuth {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<ClientIdentity, ClientAuthError> {
		let id = |name: &str| ClientIdentity::new(ClientId::parse(name).expect("client_id"));
		match authorization {
			Some("Bearer fletes") => Ok(id("app-fletes")),
			Some("Bearer publico") => Ok(id("app-publico")),
			Some("Bearer suspendido") => Ok(id("app-suspendido")),
			Some("Bearer sin-registry") => Ok(id("app-sin-registry")),
			Some("Bearer sin-scope") => Err(ClientAuthError::Forbidden),
			Some("Bearer introspeccion-caida") => Err(ClientAuthError::Unavailable),
			_ => Err(ClientAuthError::Unauthenticated),
		}
	}
}

struct ScriptedEligibility;

#[async_trait]
impl ClientEligibility for ScriptedEligibility {
	async fn check(&self, client_id: &ClientId) -> Result<(), EligibilityError> {
		match client_id.as_str() {
			"app-publico" | "app-suspendido" => Err(EligibilityError::Ineligible),
			"app-sin-registry" => Err(EligibilityError::Unavailable),
			_ => Ok(()),
		}
	}
}

struct Api {
	adapters: AuditAdapters,
	router: Router,
	audit: Arc<RecordingAuditTrail>,
	issuer: Arc<RecordingSetIssuer>,
}

fn base_adapters() -> (
	AuditAdapters,
	Arc<RecordingAuditTrail>,
	Arc<RecordingSetIssuer>,
) {
	let audit = Arc::new(RecordingAuditTrail::new());
	let issuer = Arc::new(RecordingSetIssuer::new());
	let adapters = AuditAdapters::in_memory()
		.with_admin_token(Some(ADMIN_TOKEN))
		.with_stream_audit(audit.clone())
		.with_set_issuer(issuer.clone())
		.with_transmitter(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json",
		));
	(adapters, audit, issuer)
}

/// Clientes por tokens estáticos (el adaptador provisional real).
fn api() -> Api {
	let (adapters, audit, issuer) = base_adapters();
	let adapters = adapters.with_ssf_clients(vec![
		(
			FLETES_TOKEN.to_owned(),
			ClientId::parse("app-fletes").expect("client_id"),
		),
		(
			RUTAS_TOKEN.to_owned(),
			ClientId::parse("app-rutas").expect("client_id"),
		),
	]);
	let router = build_router(adapters.http_state());
	Api {
		adapters,
		router,
		audit,
		issuer,
	}
}

/// Autenticador y elegibilidad guionados.
fn scripted_api() -> Api {
	let (mut adapters, audit, issuer) = base_adapters();
	adapters.client_authenticator = Arc::new(ScriptedAuth);
	let adapters = adapters.with_client_eligibility(Arc::new(ScriptedEligibility));
	let router = build_router(adapters.http_state());
	Api {
		adapters,
		router,
		audit,
		issuer,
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

	async fn fletes(&self, method: Method, uri: &str, body: Option<&str>) -> Reply {
		self.send(method, uri, Some(&format!("Bearer {FLETES_TOKEN}")), body)
			.await
	}

	async fn admin(&self, method: Method, uri: &str) -> Reply {
		self.send(method, uri, Some(&format!("Bearer {ADMIN_TOKEN}")), None)
			.await
	}

	async fn create_fletes(&self) -> Reply {
		self.fletes(Method::POST, "/ssf/stream", Some(PUSH_BODY))
			.await
	}

	fn audit_kinds(&self) -> Vec<StreamAuditKind> {
		self.audit
			.events()
			.iter()
			.map(|e: &StreamAuditEvent| e.kind)
			.collect()
	}
}

const PUSH_BODY: &str = r#"{"delivery":{"method":"push","endpoint_url":"https://fletes.co/ssf"},"events_requested":["session-revoked","account-disabled"]}"#;

// ---- FR-036: metadatos del transmisor --------------------------------------------

// FR-036, BR-013: el contributor aporta los campos SSF y ningún endpoint de sujetos
#[tokio::test]
async fn fr036_the_contributor_publishes_the_transmitter_metadata() {
	use identity_provider::key_management::application::ports::{
		DiscoveryContext, DiscoveryContributor, DiscoveryDocument,
	};
	let api = api();
	let contributor = api.adapters.discovery_contributor().expect("con metadatos");
	assert_eq!(contributor.context(), DiscoveryContext::AuditAndSecurity);
	let fields = contributor
		.contribute(DiscoveryDocument::SsfConfiguration)
		.await
		.expect("campos");
	for key in [
		"issuer",
		"jwks_uri",
		"configuration_endpoint",
		"status_endpoint",
		"verification_endpoint",
	] {
		assert!(fields.contains_key(key), "{key}");
	}
	assert_eq!(fields["delivery_methods_supported"], json!([PUSH, POLL]));
	assert!(
		AuditAdapters::in_memory().discovery_contributor().is_none(),
		"sin metadatos no hay contributor"
	);
}

// ---- FR-037, FR-083: acceso ----------------------------------------------------------

// FR-037: sin token o con uno inválido, 401 y nada se crea
#[tokio::test]
async fn fr037_missing_or_invalid_tokens_are_401_and_create_nothing() {
	let api = api();
	for authorization in [None, Some(""), Some("Bearer otro"), Some("Basic x")] {
		let reply = api
			.send(Method::POST, "/ssf/stream", authorization, Some(PUSH_BODY))
			.await;
		assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{authorization:?}");
		assert_eq!(reply.body["error"], "unauthenticated");
		assert_eq!(
			reply.headers.get(header::WWW_AUTHENTICATE).unwrap(),
			"Bearer"
		);
	}
	assert_eq!(
		api.fletes(Method::GET, "/ssf/stream", None).await.status,
		StatusCode::NOT_FOUND
	);
}

// FR-037, FR-083: sin scope o cliente no elegible, 403; dependencia caída, 503
#[tokio::test]
async fn fr037_fr083_forbidden_and_unavailable_do_not_create_a_stream() {
	let api = scripted_api();
	for (token, status, error) in [
		("sin-scope", StatusCode::FORBIDDEN, "forbidden"),
		("publico", StatusCode::FORBIDDEN, "forbidden"),
		("suspendido", StatusCode::FORBIDDEN, "forbidden"),
		(
			"introspeccion-caida",
			StatusCode::SERVICE_UNAVAILABLE,
			"temporarily_unavailable",
		),
		(
			"sin-registry",
			StatusCode::SERVICE_UNAVAILABLE,
			"temporarily_unavailable",
		),
	] {
		let reply = api
			.send(
				Method::POST,
				"/ssf/stream",
				Some(&format!("Bearer {token}")),
				Some(PUSH_BODY),
			)
			.await;
		assert_eq!(reply.status, status, "{token}");
		assert_eq!(reply.body["error"], error, "{token}");
		// cada ruta del cliente rechaza igual
		for (method, uri) in [
			(Method::GET, "/ssf/stream"),
			(Method::DELETE, "/ssf/stream"),
			(Method::GET, "/ssf/status"),
			(Method::POST, "/ssf/verify"),
		] {
			let reply = api
				.send(method, uri, Some(&format!("Bearer {token}")), Some("{}"))
				.await;
			assert_eq!(reply.status, status, "{token} {uri}");
		}
	}
	let ok = api
		.send(Method::GET, "/ssf/stream", Some("Bearer fletes"), None)
		.await;
	assert_eq!(
		ok.status,
		StatusCode::NOT_FOUND,
		"el cliente válido llega al caso de uso"
	);
}

// el cuerpo inválido sin credencial es 401, no 400 (la autenticación va primero)
#[tokio::test]
async fn authentication_precedes_body_validation() {
	let api = api();
	let reply = api
		.send(Method::POST, "/ssf/stream", None, Some("no es json"))
		.await;
	assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

// ---- FR-038 a FR-043 ------------------------------------------------------------------

// FR-038: crea el stream `enabled` y devuelve su configuración
#[tokio::test]
async fn fr038_creates_the_stream_and_returns_its_configuration() {
	let api = api();
	let reply = api.create_fletes().await;
	assert_eq!(reply.status, StatusCode::CREATED);
	let body = &reply.body;
	assert_eq!(body["stream_id"], "app-fletes");
	assert_eq!(body["aud"], "app-fletes");
	assert_eq!(body["iss"], "https://idp.yimall.co");
	assert_eq!(body["delivery"]["method"], PUSH);
	assert_eq!(body["delivery"]["endpoint_url"], "https://fletes.co/ssf");
	assert_eq!(body["events_requested"].as_array().unwrap().len(), 2);
	assert_eq!(
		body["events_delivered"],
		json!([SESSION_REVOKED, ACCOUNT_DISABLED])
	);
	assert_eq!(body["events_supported"].as_array().unwrap().len(), 6);
	assert_eq!(
		api.fletes(Method::GET, "/ssf/status", None).await.body["status"],
		"enabled"
	);
	assert_eq!(api.audit_kinds(), vec![StreamAuditKind::Created]);
}

// FR-038, BR-020: un cliente tercero crea con entrega poll; la configuración
// anuncia el endpoint de poll del transmisor
#[tokio::test]
async fn fr038_br020_a_second_client_creates_a_poll_stream() {
	let api = api();
	let reply = api
		.send(
			Method::POST,
			"/ssf/stream",
			Some(&format!("Bearer {RUTAS_TOKEN}")),
			Some(r#"{"delivery":{"method":"poll"},"events_requested":["credential-change"]}"#),
		)
		.await;
	assert_eq!(reply.status, StatusCode::CREATED);
	assert_eq!(reply.body["delivery"]["method"], POLL);
	assert_eq!(
		reply.body["delivery"]["endpoint_url"],
		"https://idp.yimall.co/ssf/poll"
	);
	// el stream de otro cliente no se ve
	assert_eq!(
		api.fletes(Method::GET, "/ssf/stream", None).await.status,
		StatusCode::NOT_FOUND
	);
}

// FR-039: un segundo stream es 409 y deja uno solo
#[tokio::test]
async fn fr039_a_second_stream_is_409() {
	let api = api();
	api.create_fletes().await;
	let reply = api
		.fletes(
			Method::POST,
			"/ssf/stream",
			Some(r#"{"delivery":{"method":"poll"},"events_requested":["account-enabled"]}"#),
		)
		.await;
	assert_eq!(reply.status, StatusCode::CONFLICT);
	assert_eq!(reply.body["error"], "conflict");
	let kept = api.fletes(Method::GET, "/ssf/stream", None).await;
	assert_eq!(kept.body["delivery"]["method"], PUSH);
}

// 400: cuerpos inválidos, sin efectos
#[tokio::test]
async fn invalid_bodies_are_400_and_create_nothing() {
	let api = api();
	for body in [
		"no es json",
		"[]",
		"{}",
		r#"{"delivery":{"method":"push"},"events_requested":["session-revoked"]}"#,
		r#"{"delivery":{"method":"push","endpoint_url":"http://fletes.co"},"events_requested":["session-revoked"]}"#,
		r#"{"delivery":{"method":"carrier-pigeon"},"events_requested":["session-revoked"]}"#,
		r#"{"delivery":{"method":"poll"},"events_requested":[]}"#,
	] {
		let reply = api.fletes(Method::POST, "/ssf/stream", Some(body)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
		assert_eq!(reply.body["error"], "invalid_request", "{body}");
	}
	assert_eq!(
		api.fletes(Method::GET, "/ssf/stream", None).await.status,
		StatusCode::NOT_FOUND
	);
}

// FR-040: leer sin stream es 404 `not_found`
#[tokio::test]
async fn fr040_reading_without_a_stream_is_404() {
	let api = api();
	let reply = api.fletes(Method::GET, "/ssf/stream", None).await;
	assert_eq!(reply.status, StatusCode::NOT_FOUND);
	assert_eq!(reply.body["error"], "not_found");
	assert_eq!(
		api.fletes(Method::GET, "/ssf/status", None).await.status,
		StatusCode::NOT_FOUND
	);
}

// FR-041, FR-043: PATCH y PUT cambian la entrega; el estado se conserva
#[tokio::test]
async fn fr041_fr043_patch_and_put_update_the_configuration() {
	let api = api();
	api.create_fletes().await;
	for (method, body, expected_method) in [
		(Method::PATCH, r#"{"delivery":{"method":"poll"}}"#, POLL),
		(
			Method::PUT,
			r#"{"delivery":{"method":"push","endpoint_url":"https://fletes.co/nuevo"}}"#,
			PUSH,
		),
	] {
		let reply = api.fletes(method, "/ssf/stream", Some(body)).await;
		assert_eq!(reply.status, StatusCode::OK);
		assert_eq!(reply.body["delivery"]["method"], expected_method);
		let read = api.fletes(Method::GET, "/ssf/stream", None).await;
		assert_eq!(read.body, reply.body);
	}
	let read = api.fletes(Method::GET, "/ssf/stream", None).await;
	assert_eq!(
		read.body["delivery"]["endpoint_url"],
		"https://fletes.co/nuevo"
	);
	assert_eq!(read.body["events_requested"].as_array().unwrap().len(), 2);
	assert_eq!(
		api.fletes(Method::GET, "/ssf/status", None).await.body["status"],
		"enabled"
	);
	let missing = api
		.send(
			Method::PATCH,
			"/ssf/stream",
			Some(&format!("Bearer {RUTAS_TOKEN}")),
			Some("{}"),
		)
		.await;
	assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

// FR-042: eliminar es 204 y el stream desaparece
#[tokio::test]
async fn fr042_deleting_returns_204_and_removes_the_stream() {
	let api = api();
	api.create_fletes().await;
	let reply = api.fletes(Method::DELETE, "/ssf/stream", None).await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	assert_eq!(
		api.fletes(Method::GET, "/ssf/stream", None).await.status,
		StatusCode::NOT_FOUND
	);
	assert_eq!(
		api.fletes(Method::DELETE, "/ssf/stream", None).await.status,
		StatusCode::NOT_FOUND
	);
	assert_eq!(
		api.audit_kinds(),
		vec![StreamAuditKind::Created, StreamAuditKind::Deleted]
	);
}

// FR-044: cambiar y leer el estado; uno inválido es 400
#[tokio::test]
async fn fr044_the_client_changes_and_reads_its_status() {
	let api = api();
	api.create_fletes().await;
	let reply = api
		.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"paused"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(
		reply.body,
		json!({"stream_id": "app-fletes", "status": "paused"})
	);
	assert_eq!(
		api.fletes(Method::GET, "/ssf/status", None).await.body["status"],
		"paused"
	);
	// FR-044: reactivar lo que el propio cliente pausó
	let reply = api
		.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"enabled"}"#))
		.await;
	assert_eq!(reply.body["status"], "enabled");
	for bad in [r#"{"status":"on"}"#, "{}", "no es json"] {
		let reply = api.fletes(Method::POST, "/ssf/status", Some(bad)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{bad}");
	}
}

// FR-045: el SET de verificación lleva el `state`
#[tokio::test]
async fn fr045_verification_requests_a_set_with_the_state() {
	let api = api();
	api.create_fletes().await;
	let reply = api
		.fletes(Method::POST, "/ssf/verify", Some(r#"{"state":"abc123"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	let asked = api.issuer.verifications();
	assert_eq!(asked.len(), 1);
	assert_eq!(asked[0].0.as_str(), "app-fletes");
	assert_eq!(asked[0].1, "abc123");
	assert!(api.audit_kinds().contains(&StreamAuditKind::Verified));
	for bad in ["{}", r#"{"state":""}"#, "no es json"] {
		assert_eq!(
			api.fletes(Method::POST, "/ssf/verify", Some(bad))
				.await
				.status,
			StatusCode::BAD_REQUEST,
			"{bad}"
		);
	}
	assert_eq!(api.issuer.verifications().len(), 1);
}

// sin stream, la verificación es 404; en pausa, 409 sin emitir
#[tokio::test]
async fn verification_without_a_stream_is_404_and_when_paused_is_409() {
	let api = api();
	let body = r#"{"state":"x"}"#;
	assert_eq!(
		api.fletes(Method::POST, "/ssf/verify", Some(body))
			.await
			.status,
		StatusCode::NOT_FOUND
	);
	api.create_fletes().await;
	api.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"paused"}"#))
		.await;
	let reply = api.fletes(Method::POST, "/ssf/verify", Some(body)).await;
	assert_eq!(reply.status, StatusCode::CONFLICT);
	assert_eq!(reply.body["error"], "stream_not_enabled");
	assert!(api.issuer.verifications().is_empty());
}

// sin metadatos del transmisor (falta el `iss`) el emisor falla cerrado: 503, sin SET
#[tokio::test]
async fn without_a_set_issuer_verification_fails_closed_with_503() {
	let adapters = AuditAdapters::in_memory().with_ssf_clients(vec![(
		FLETES_TOKEN.to_owned(),
		ClientId::parse("app-fletes").unwrap(),
	)]);
	let api = Api {
		router: build_router(adapters.http_state()),
		adapters,
		audit: Arc::new(RecordingAuditTrail::new()),
		issuer: Arc::new(RecordingSetIssuer::new()),
	};
	api.create_fletes().await;
	let reply = api
		.fletes(Method::POST, "/ssf/verify", Some(r#"{"state":"x"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(reply.body["error"], "temporarily_unavailable");
}

/// Un firmante de prueba que puede caerse.
struct TestSigner(bool);

#[async_trait]
impl SetSigner for TestSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		if self.0 {
			Ok(format!("h.{}.s", claims.len()))
		} else {
			Err(SetSignError)
		}
	}
}

/// API con el emisor real (sin `with_set_issuer`) y el firmante dado.
fn real_issuer_api(signer: TestSigner) -> Api {
	let adapters = AuditAdapters::in_memory()
		.with_stream_audit(Arc::new(RecordingAuditTrail::new()))
		.with_set_signer(Arc::new(signer))
		.with_transmitter(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json",
		))
		.with_ssf_clients(vec![(
			FLETES_TOKEN.to_owned(),
			ClientId::parse("app-fletes").unwrap(),
		)]);
	Api {
		router: build_router(adapters.http_state()),
		adapters,
		audit: Arc::new(RecordingAuditTrail::new()),
		issuer: Arc::new(RecordingSetIssuer::new()),
	}
}

// FR-045, FR-049: con el emisor real el SET de verificación se firma y queda
// en `pending_sets` del stream con el `state`, `iss` y `aud`
#[tokio::test]
async fn fr045_the_real_issuer_leaves_a_signed_verification_set_for_the_stream() {
	let api = real_issuer_api(TestSigner(true));
	api.create_fletes().await;
	let reply = api
		.fletes(Method::POST, "/ssf/verify", Some(r#"{"state":"abc123"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	let sets = api
		.adapters
		.pending_set_store
		.deliverable_for_client(&ClientId::parse("app-fletes").unwrap(), 10)
		.await
		.unwrap();
	assert_eq!(sets.len(), 1);
	assert!(sets[0].jws().unwrap().starts_with("h."));
	let claims: Value = serde_json::from_str(sets[0].claims()).unwrap();
	assert_eq!(claims["aud"], "app-fletes");
	assert_eq!(claims["iss"], "https://idp.yimall.co");
	assert_eq!(
		claims["events"]["https://schemas.openid.net/secevent/ssf/event-type/verification"]["state"],
		"abc123"
	);
}

// BR-025: con `key-management` caído la verificación no se pierde: 204 y el
// SET queda pendiente de firma con su primer reintento reprogramado
#[tokio::test]
async fn br025_a_signing_outage_leaves_the_verification_pending_unsigned() {
	let api = real_issuer_api(TestSigner(false));
	api.create_fletes().await;
	let reply = api
		.fletes(Method::POST, "/ssf/verify", Some(r#"{"state":"abc123"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	let client = ClientId::parse("app-fletes").unwrap();
	assert!(
		api.adapters
			.pending_set_store
			.deliverable_for_client(&client, 10)
			.await
			.unwrap()
			.is_empty()
	);
	let later = Timestamp::from_epoch_secs(
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.unwrap()
			.as_secs() as i64
			+ 10,
	);
	let unsigned = api
		.adapters
		.pending_set_store
		.claim_unsigned_due(later, 10)
		.await
		.unwrap();
	assert_eq!(unsigned.len(), 1);
	assert_eq!(unsigned[0].sign_attempts(), 1);
}

// FR-046: events_delivered = pedidos ∩ BR-016
#[tokio::test]
async fn fr046_only_requested_supported_events_are_delivered() {
	let api = api();
	let reply = api
		.fletes(
			Method::POST,
			"/ssf/stream",
			Some(
				r#"{"delivery":{"method":"poll"},"events_requested":["session-revoked","https://ejemplo.co/otro"]}"#,
			),
		)
		.await;
	assert_eq!(reply.status, StatusCode::CREATED);
	assert_eq!(reply.body["events_delivered"], json!([SESSION_REVOKED]));
	assert_eq!(reply.body["events_requested"].as_array().unwrap().len(), 2);
	// pedir solo lo que no se soporta no entrega nada
	let reply = api
		.fletes(
			Method::PATCH,
			"/ssf/stream",
			Some(r#"{"events_requested":["https://ejemplo.co/otro"]}"#),
		)
		.await;
	assert_eq!(reply.body["events_delivered"], json!([]));
}

// ---- FR-047, FR-048: administrador ---------------------------------------------------

// FR-047: configuración y estado; FR-008: autenticación
#[tokio::test]
async fn fr047_the_administrator_reads_configuration_and_status() {
	let api = api();
	api.create_fletes().await;
	let reply = api.admin(Method::GET, "/admin/streams/app-fletes").await;
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.body["stream_id"], "app-fletes");
	assert_eq!(reply.body["status"], "enabled");
	assert_eq!(reply.body["delivery"]["method"], PUSH);
	assert_eq!(
		reply.headers.get(header::CACHE_CONTROL).unwrap(),
		"no-store"
	);
	let none = api.admin(Method::GET, "/admin/streams/app-rutas").await;
	assert_eq!(none.status, StatusCode::NOT_FOUND);
	assert_eq!(none.body["error"], "not_found");
	let anonymous = api
		.send(Method::GET, "/admin/streams/app-fletes", None, None)
		.await;
	assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
	// el token de un cliente no es de administrador
	let client = api
		.fletes(Method::GET, "/admin/streams/app-fletes", None)
		.await;
	assert_eq!(client.status, StatusCode::UNAUTHORIZED);
	let bad_id = api.admin(Method::GET, "/admin/streams/con%20espacio").await;
	assert_eq!(bad_id.status, StatusCode::BAD_REQUEST);
}

// FR-048, FR-071: el administrador deshabilita; el cliente no reactiva
#[tokio::test]
async fn fr048_fr071_disabling_is_204_and_the_client_cannot_re_enable() {
	let api = api();
	api.create_fletes().await;
	let reply = api
		.admin(Method::POST, "/admin/streams/app-fletes/disable")
		.await;
	assert_eq!(reply.status, StatusCode::NO_CONTENT);
	assert_eq!(
		reply.headers.get(header::CACHE_CONTROL).unwrap(),
		"no-store"
	);
	assert_eq!(
		api.admin(Method::GET, "/admin/streams/app-fletes")
			.await
			.body["status"],
		"disabled"
	);
	let reply = api
		.fletes(Method::POST, "/ssf/status", Some(r#"{"status":"enabled"}"#))
		.await;
	assert_eq!(reply.status, StatusCode::FORBIDDEN);
	assert_eq!(reply.body["error"], "forbidden");
	assert_eq!(
		api.fletes(Method::GET, "/ssf/status", None).await.body["status"],
		"disabled"
	);
	// deshabilitar otra vez es idempotente y no audita de nuevo
	let again = api
		.admin(Method::POST, "/admin/streams/app-fletes/disable")
		.await;
	assert_eq!(again.status, StatusCode::NO_CONTENT);
	let disables = api
		.audit_kinds()
		.iter()
		.filter(|kind| **kind == StreamAuditKind::Disabled)
		.count();
	assert_eq!(disables, 1);
	let events = api.audit.events();
	let disabled = events
		.iter()
		.find(|e| e.kind == StreamAuditKind::Disabled)
		.expect("evento");
	assert!(matches!(
		disabled.actor,
		identity_provider::audit_and_security::application::ports::AuditActor::Administrator(_)
	));
}

#[tokio::test]
async fn disabling_requires_the_administrator_and_an_existing_stream() {
	let api = api();
	assert_eq!(
		api.admin(Method::POST, "/admin/streams/app-fletes/disable")
			.await
			.status,
		StatusCode::NOT_FOUND
	);
	api.create_fletes().await;
	let anonymous = api
		.send(
			Method::POST,
			"/admin/streams/app-fletes/disable",
			None,
			None,
		)
		.await;
	assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
	assert_eq!(
		api.admin(Method::GET, "/admin/streams/app-fletes")
			.await
			.body["status"],
		"enabled"
	);
}

// ---- cabeceras (FR-030 a FR-035) -----------------------------------------------------

// toda respuesta de /ssf lleva `no-store` y las cabeceras comunes
#[tokio::test]
async fn ssf_responses_are_not_cacheable_and_carry_the_common_headers() {
	let api = api();
	let replies = [
		api.create_fletes().await,
		api.fletes(Method::GET, "/ssf/stream", None).await,
		api.send(Method::GET, "/ssf/stream", None, None).await,
		api.fletes(Method::GET, "/ssf/status", None).await,
	];
	for reply in replies {
		assert_eq!(
			reply.headers.get(header::CACHE_CONTROL).unwrap(),
			"no-store"
		);
		assert_eq!(
			reply.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
			"nosniff"
		);
		assert!(
			reply
				.headers
				.contains_key(header::STRICT_TRANSPORT_SECURITY)
		);
	}
}

// NFR-005: los errores no reproducen el cuerpo recibido ni el token
#[tokio::test]
async fn errors_do_not_echo_the_request_body_or_the_token() {
	let api = api();
	let secret = "secreto-del-cliente-9876";
	let reply = api
		.fletes(
			Method::POST,
			"/ssf/stream",
			Some(&format!(
				r#"{{"delivery":{{"method":"push","endpoint_url":"http://{secret}.co"}},"events_requested":["a"]}}"#
			)),
		)
		.await;
	assert_eq!(reply.status, StatusCode::BAD_REQUEST);
	let text = reply.body.to_string();
	assert!(
		!text.contains(secret) && !text.contains(FLETES_TOKEN),
		"{text}"
	);
}
