//! Construcción de los adaptadores del contexto (memoria o PostgreSQL), al
//! estilo de `KeyManagementAdapters`. Aún sin cablear en `app.rs` (T-07).

use std::sync::Arc;

use super::admin_auth::StaticTokenAdminAuthenticator;
use super::memory::InMemoryStore;
use super::noop_alert_sink::NoopAlertSink;
use super::postgres::{
	self, PgPool, PoolSettings, PostgresAlertQueries, PostgresCentralEventQueries,
	PostgresIpBlockQueries, PostgresUnitOfWork, PostgresWebhookDeliveryStore, StorageInitError,
};
use super::system_clock::SystemClock;
use super::webhook_http::{HttpWebhookSender, WebhookConfig};
use crate::audit_and_security::application::ports::{
	AdminAuthenticator, AlertQueries, AlertSink, CentralEventQueries, Clock, IpBlockQueries,
	IpBlockQuery, UnitOfWork, WebhookDeliveryStore, WebhookSender,
};
use crate::audit_and_security::application::{
	ApprovedTypes, CentralCopySubscriber, CheckIpBlocked, DeliverPendingWebhooks, DetectionRules,
	EvaluateDetections, ListIpBlocks, PurgeExpiredEvents, QueryAlerts, QueryCentralEvents,
	UnblockIp,
};
use crate::audit_and_security::domain::OriginContext;
use crate::audit_and_security::interface::http::AuditHttpState;

/// Límite de cuerpo por omisión del router de este contexto (como el de los
/// demás: la API solo recibe consultas `GET`).
const DEFAULT_MAX_BODY_BYTES: usize = 64 * 1024;

/// Los almacenes de un respaldo (memoria o PostgreSQL).
struct Storage {
	unit_of_work: Arc<dyn UnitOfWork>,
	queries: Arc<dyn CentralEventQueries>,
	alert_queries: Arc<dyn AlertQueries>,
	ip_block_queries: Arc<dyn IpBlockQueries>,
	webhook_store: Arc<dyn WebhookDeliveryStore>,
}

#[derive(Clone)]
pub struct AuditAdapters {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	pub queries: Arc<dyn CentralEventQueries>,
	pub alert_queries: Arc<dyn AlertQueries>,
	pub ip_block_queries: Arc<dyn IpBlockQueries>,
	/// Cola de entregas al webhook (se llena dentro de la transacción de la
	/// ingesta solo si hay webhook configurado).
	pub webhook_store: Arc<dyn WebhookDeliveryStore>,
	/// Envío al webhook del operador; `None` si no está configurado
	/// (decisión 6): entonces no se crea ninguna entrega (FR-018, FR-022).
	pub webhook_sender: Option<Arc<dyn WebhookSender>>,
	pub clock: Arc<dyn Clock>,
	/// Autenticación de la API de administración (ACL, decisión 3). Por
	/// defecto, cerrada: deniega todo hasta configurar un token.
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// Destino de las alertas nuevas: el bloqueo de IP y el webhook (T-03)
	/// se enganchan aquí. Por defecto no hace nada.
	pub alert_sink: Arc<dyn AlertSink>,
	/// Tipos de evento que alimentan las detecciones (ver
	/// [`DetectionRules`]). Por defecto, solo lo documentado.
	pub detection_rules: DetectionRules,
}

impl AuditAdapters {
	/// Almacenamiento en memoria (solo desarrollo y pruebas).
	pub fn in_memory() -> Self {
		let store = InMemoryStore::new();
		Self::with_storage(Storage {
			unit_of_work: Arc::new(store.clone()),
			queries: Arc::new(store.clone()),
			alert_queries: Arc::new(store.clone()),
			ip_block_queries: Arc::new(store.clone()),
			webhook_store: Arc::new(store),
		})
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(pool: PgPool) -> Self {
		Self::with_storage(Storage {
			unit_of_work: Arc::new(PostgresUnitOfWork::new(pool.clone())),
			queries: Arc::new(PostgresCentralEventQueries::new(pool.clone())),
			alert_queries: Arc::new(PostgresAlertQueries::new(pool.clone())),
			ip_block_queries: Arc::new(PostgresIpBlockQueries::new(pool.clone())),
			webhook_store: Arc::new(PostgresWebhookDeliveryStore::new(pool)),
		})
	}

	/// Abre el pool sobre el esquema `idp_audit_and_security`, aplica las
	/// migraciones y arma los adaptadores PostgreSQL.
	pub async fn connect_postgres(
		url: &str,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		let pool = postgres::connect_pool_from_url(url, settings).await?;
		postgres::migrate(&pool).await?;
		Ok(Self::postgres(pool))
	}

	fn with_storage(storage: Storage) -> Self {
		Self {
			unit_of_work: storage.unit_of_work,
			queries: storage.queries,
			alert_queries: storage.alert_queries,
			ip_block_queries: storage.ip_block_queries,
			webhook_store: storage.webhook_store,
			webhook_sender: None,
			clock: Arc::new(SystemClock),
			admin_authenticator: Arc::new(StaticTokenAdminAuthenticator::new(None)),
			alert_sink: Arc::new(NoopAlertSink),
			detection_rules: DetectionRules::documented(),
		}
	}

	/// Autentica la API de administración con el token estático
	/// `IDP_ADMIN_TOKEN` (adaptador provisional; desviación de FR-008). Sin
	/// token (`None` o vacío) la API deniega todo.
	pub fn with_admin_token(mut self, token: Option<&str>) -> Self {
		self.admin_authenticator = Arc::new(StaticTokenAdminAuthenticator::new(token));
		self
	}

	/// Configura el webhook de alertas (`IDP_ALERT_WEBHOOK_URL` y
	/// `IDP_ALERT_WEBHOOK_SECRET`, decisión 6): desde aquí cada alerta nueva
	/// deja una entrega pendiente. Debe llamarse **antes** de
	/// `central_copy_subscriber`.
	pub fn with_webhook(self, config: WebhookConfig) -> Self {
		self.with_webhook_sender(Arc::new(HttpWebhookSender::new(config)))
	}

	/// Igual que [`Self::with_webhook`] con un envío propio (pruebas).
	pub fn with_webhook_sender(mut self, sender: Arc<dyn WebhookSender>) -> Self {
		self.webhook_sender = Some(sender);
		self
	}

	/// Sustituye el reloj (pruebas).
	pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
		self.clock = clock;
		self
	}

	/// Sustituye el destino de las alertas (T-03 y pruebas).
	pub fn with_alert_sink(mut self, sink: Arc<dyn AlertSink>) -> Self {
		self.alert_sink = sink;
		self
	}

	/// Sustituye los tipos de evento que alimentan las detecciones.
	pub fn with_detection_rules(mut self, rules: DetectionRules) -> Self {
		self.detection_rules = rules;
		self
	}

	/// El suscriptor del outbox de un contexto de origen, con sus tipos
	/// documentados más los que alimentan las detecciones, y con las
	/// detecciones encadenadas a la ingesta. Quien arranque lo registra en
	/// el `SubscriberRegistry` de ese contexto por cada tipo de
	/// `approved_types()` (decisión 9).
	pub fn central_copy_subscriber(&self, origin: OriginContext) -> Arc<CentralCopySubscriber> {
		let approved =
			ApprovedTypes::documented(origin).with_extra(self.detection_rules.types_for(origin));
		Arc::new(
			CentralCopySubscriber::new(
				origin,
				approved,
				self.unit_of_work.clone(),
				self.clock.clone(),
			)
			.with_detection(
				Arc::new(
					EvaluateDetections::new(self.detection_rules.clone())
						.with_webhook_deliveries(self.webhook_sender.is_some()),
				),
				self.alert_sink.clone(),
			),
		)
	}

	pub fn query_central_events(&self) -> QueryCentralEvents {
		QueryCentralEvents::new(self.admin_authenticator.clone(), self.queries.clone())
	}

	pub fn query_alerts(&self) -> QueryAlerts {
		QueryAlerts::new(self.admin_authenticator.clone(), self.alert_queries.clone())
	}

	pub fn list_ip_blocks(&self) -> ListIpBlocks {
		ListIpBlocks::new(
			self.admin_authenticator.clone(),
			self.ip_block_queries.clone(),
			self.clock.clone(),
		)
	}

	pub fn unblock_ip(&self) -> UnblockIp {
		UnblockIp::new(
			self.admin_authenticator.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// «¿IP bloqueada?» para los demás contextos y para
	/// [`reject_blocked_ip`](crate::audit_and_security::interface::http::reject_blocked_ip).
	pub fn ip_block_query(&self) -> Arc<dyn IpBlockQuery> {
		Arc::new(CheckIpBlocked::new(
			self.ip_block_queries.clone(),
			self.clock.clone(),
		))
	}

	/// Ejecutor de entregas pendientes al webhook; `None` sin webhook
	/// configurado. Quien arranque el proceso lo invoca periódicamente (T-07).
	pub fn deliver_pending_webhooks(&self) -> Option<DeliverPendingWebhooks> {
		self.webhook_sender.as_ref().map(|sender| {
			DeliverPendingWebhooks::new(
				self.webhook_store.clone(),
				sender.clone(),
				self.clock.clone(),
			)
		})
	}

	pub fn purge_expired_events(&self) -> PurgeExpiredEvents {
		PurgeExpiredEvents::new(self.unit_of_work.clone(), self.clock.clone())
	}

	/// Estado del router HTTP de este contexto.
	pub fn http_state(&self) -> AuditHttpState {
		AuditHttpState {
			query_events: Arc::new(self.query_central_events()),
			query_alerts: Arc::new(self.query_alerts()),
			list_ip_blocks: Arc::new(self.list_ip_blocks()),
			unblock_ip: Arc::new(self.unblock_ip()),
			max_body_bytes: DEFAULT_MAX_BODY_BYTES,
		}
	}
}
