//! Fixture de las pruebas HTTP: el router real con adaptadores en memoria,
//! reloj manual, generador determinista y `JwksFetcher` falso.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::app::{Adapters, build_app_with};
use identity_provider::client_registry::application::ports::{
	AdminAuthenticator, Clock, EventPublisher, JwksFetcher, SecretGenerator, SecretHasher,
	UnitOfWork,
};
use identity_provider::client_registry::application::queries::ClientQueries;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::client_registry::infrastructure::crypto::Sha256SecretHasher;
use identity_provider::client_registry::infrastructure::key_management_acl::InProcessAlgorithmCatalog;
use identity_provider::client_registry::infrastructure::memory::{
	InMemoryEventPublisher, InMemoryStore, ManualClock,
};
use identity_provider::outbox::SubscriberRegistry;
use serde_json::Value;
use tower::ServiceExt;

use super::{
	ADMIN_AUTH, FakeJwksFetcher, IP_A, REGISTRATION_ENDPOINT, T0, TestAdminAuthenticator,
	TestGenerator, ts,
};

/// Configuración de la aplicación para pruebas (los datos de TLS no se usan:
/// el router se ejercita sin socket).
pub fn app_config(max_body_bytes: usize) -> AppConfig {
	AppConfig {
		bind_addr: "127.0.0.1:0".parse().expect("dirección válida"),
		tls_cert_path: "sin-uso.pem".into(),
		tls_key_path: "sin-uso.key".into(),
		registration_endpoint: REGISTRATION_ENDPOINT.to_owned(),
		admin_token: None,
		max_body_bytes,
		database_url: None,
		context_databases: Default::default(),
	}
}

pub struct HttpFixture {
	pub app: Router,
	pub store: InMemoryStore,
	pub clock: ManualClock,
	pub jwks: Arc<FakeJwksFetcher>,
	pub generator: Arc<TestGenerator>,
	pub publisher: InMemoryEventPublisher,
	pub auth: Arc<TestAdminAuthenticator>,
}

impl HttpFixture {
	pub fn new() -> Self {
		Self::with_max_body(64 * 1024)
	}

	pub fn with_max_body(max_body_bytes: usize) -> Self {
		let store = InMemoryStore::new();
		let clock = ManualClock::new(ts(T0));
		let jwks = Arc::new(FakeJwksFetcher::default());
		let generator = Arc::new(TestGenerator::default());
		let publisher = InMemoryEventPublisher::new();
		let auth = Arc::new(TestAdminAuthenticator::default());

		let unit_of_work: Arc<dyn UnitOfWork> = Arc::new(store.clone());
		let queries: Arc<dyn ClientQueries> = Arc::new(store.clone());
		let hasher: Arc<dyn SecretHasher> = Arc::new(Sha256SecretHasher);
		let generator_port: Arc<dyn SecretGenerator> = generator.clone();
		let clock_port: Arc<dyn Clock> = Arc::new(clock.clone());
		let jwks_port: Arc<dyn JwksFetcher> = jwks.clone();
		let publisher_port: Arc<dyn EventPublisher> = Arc::new(publisher.clone());
		let admin_authenticator: Arc<dyn AdminAuthenticator> = auth.clone();

		let app = build_app_with(
			&app_config(max_body_bytes),
			Adapters {
				unit_of_work,
				queries,
				hasher,
				generator: generator_port,
				clock: clock_port,
				jwks_fetcher: jwks_port,
				publisher: publisher_port,
				admin_authenticator,
				algorithm_catalog: Arc::new(InProcessAlgorithmCatalog::default()),
				outbox: Arc::new(store.outbox()),
				subscribers: SubscriberRegistry::new(),
				storage_probe: Arc::new(identity_provider::app::InMemoryProbe),
			},
		);
		Self {
			app,
			store,
			clock,
			jwks,
			generator,
			publisher,
			auth,
		}
	}

	pub fn request(&self, method: &str, path: &str) -> RequestBuilder<'_> {
		RequestBuilder {
			fixture: self,
			method: method.to_owned(),
			path: path.to_owned(),
			ip: IP_A.to_owned(),
			headers: Vec::new(),
			body: Vec::new(),
		}
	}

	pub fn get(&self, path: &str) -> RequestBuilder<'_> {
		self.request("GET", path)
	}

	pub fn post(&self, path: &str) -> RequestBuilder<'_> {
		self.request("POST", path)
	}

	pub fn put(&self, path: &str) -> RequestBuilder<'_> {
		self.request("PUT", path)
	}

	pub fn delete(&self, path: &str) -> RequestBuilder<'_> {
		self.request("DELETE", path)
	}

	/// Registro (abierto o con token) desde `ip`.
	pub async fn register(&self, ip: &str, bearer: Option<&str>, body: &Value) -> Response {
		let mut request = self.post("/register").ip(ip).json(body);
		if let Some(token) = bearer {
			request = request.bearer(token);
		}
		request.send().await
	}

	/// Registro abierto que debe salir bien: `(client_id, registration_access_token)`.
	pub async fn registered(&self, ip: &str, body: &Value) -> (String, String) {
		let response = self.register(ip, None, body).await;
		assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
		let json = response.json();
		(
			json["client_id"].as_str().expect("client_id").to_owned(),
			json["registration_access_token"]
				.as_str()
				.expect("registration_access_token")
				.to_owned(),
		)
	}

	/// Emite un initial access token como administrador y devuelve su valor.
	pub async fn issue_initial_token(&self) -> (String, String) {
		let response = self
			.post("/admin/initial-access-tokens")
			.admin()
			.send()
			.await;
		assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
		let json = response.json();
		(
			json["id"].as_str().expect("id").to_owned(),
			json["initial_access_token"]
				.as_str()
				.expect("initial_access_token")
				.to_owned(),
		)
	}

	/// Acción de administración sobre un cliente que debe salir bien.
	pub async fn admin_action(&self, client_id: &str, action: &str) -> Value {
		let response = self
			.post(&format!("/admin/clients/{client_id}/{action}"))
			.admin()
			.send()
			.await;
		assert_eq!(response.status, StatusCode::OK, "{}", response.text());
		response.json()
	}
}

pub struct RequestBuilder<'a> {
	fixture: &'a HttpFixture,
	method: String,
	path: String,
	ip: String,
	headers: Vec<(String, String)>,
	body: Vec<u8>,
}

impl RequestBuilder<'_> {
	/// IP del socket de origen (la que ve `ConnectInfo`).
	pub fn ip(mut self, ip: &str) -> Self {
		self.ip = ip.to_owned();
		self
	}

	pub fn header(mut self, name: &str, value: &str) -> Self {
		self.headers.push((name.to_owned(), value.to_owned()));
		self
	}

	pub fn bearer(self, token: &str) -> Self {
		self.header("Authorization", &format!("Bearer {token}"))
	}

	pub fn admin(self) -> Self {
		self.header("Authorization", ADMIN_AUTH)
	}

	pub fn json(mut self, body: &Value) -> Self {
		self.body = serde_json::to_vec(body).expect("JSON serializable");
		self.header("Content-Type", "application/json")
	}

	pub fn raw_body(mut self, body: impl Into<Vec<u8>>) -> Self {
		self.body = body.into();
		self.header("Content-Type", "application/json")
	}

	pub async fn send(self) -> Response {
		let socket: SocketAddr = match self.ip.parse::<std::net::IpAddr>() {
			Ok(ip) => SocketAddr::new(ip, 40_000),
			Err(_) => panic!("IP de prueba inválida: {}", self.ip),
		};
		let mut builder = Request::builder()
			.method(Method::from_bytes(self.method.as_bytes()).expect("método válido"))
			.uri(&self.path);
		for (name, value) in &self.headers {
			builder = builder.header(name, value);
		}
		let mut request = builder
			.body(Body::from(self.body))
			.expect("solicitud válida");
		request.extensions_mut().insert(ConnectInfo(socket));
		let response = self
			.fixture
			.app
			.clone()
			.oneshot(request)
			.await
			.expect("el router no falla");
		let (parts, body) = response.into_parts();
		let body = body.collect().await.expect("cuerpo legible").to_bytes();
		Response {
			status: parts.status,
			headers: parts.headers,
			body,
		}
	}
}

pub struct Response {
	pub status: StatusCode,
	pub headers: HeaderMap,
	pub body: Bytes,
}

impl Response {
	pub fn text(&self) -> String {
		String::from_utf8_lossy(&self.body).into_owned()
	}

	pub fn json(&self) -> Value {
		serde_json::from_slice(&self.body)
			.unwrap_or_else(|error| panic!("cuerpo no JSON ({error}): {}", self.text()))
	}

	pub fn header(&self, name: &str) -> Option<&str> {
		self.headers.get(name).and_then(|value| value.to_str().ok())
	}

	pub fn content_type(&self) -> Option<&str> {
		self.header(header::CONTENT_TYPE.as_str())
	}

	/// RFC 7591/7592: las respuestas no se guardan en caché.
	pub fn assert_not_cacheable(&self) {
		assert_eq!(self.header("cache-control"), Some("no-store"), "{self:?}");
		assert_eq!(self.header("pragma"), Some("no-cache"), "{self:?}");
	}
}

impl std::fmt::Debug for Response {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Response")
			.field("status", &self.status)
			.field("headers", &self.headers)
			.field("body", &self.text())
			.finish()
	}
}

impl HttpFixture {
	/// Clientes guardados (consulta directa al almacén).
	pub async fn store_client_count(&self) -> usize {
		self.store.list_clients().await.expect("lista").len()
	}
}

impl HttpFixture {
	/// Eventos de auditoría guardados.
	pub async fn store_audit_len(&self) -> usize {
		self.store
			.list_audit_events()
			.await
			.expect("auditoría")
			.len()
	}

	/// Detalle de un cliente por la API de administración.
	pub async fn admin_detail(&self, client_id: &str) -> Value {
		let response = self
			.get(&format!("/admin/clients/{client_id}"))
			.admin()
			.send()
			.await;
		assert_eq!(response.status, StatusCode::OK, "{}", response.text());
		response.json()
	}
}
