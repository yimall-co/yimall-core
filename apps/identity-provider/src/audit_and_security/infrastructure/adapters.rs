//! Construcción de los adaptadores del contexto (memoria o PostgreSQL), al
//! estilo de `KeyManagementAdapters`. `app.rs` los cablea (T-07).

use std::sync::Arc;

use super::admin_auth::StaticTokenAdminAuthenticator;
use super::client_auth::{StaticClientAuthenticator, StaticClientEligibility};
use super::key_management_acl::AuditDiscoveryContributor;
use super::membership::StaticClientMembership;
use super::memory::InMemoryStore;
use super::noop_alert_sink::NoopAlertSink;
use super::postgres::{
	self, PgPool, PoolSettings, PostgresAlertQueries, PostgresAuditEvents,
	PostgresCentralEventQueries, PostgresIpBlockQueries, PostgresPendingSetStore,
	PostgresStreamQueries, PostgresUnitOfWork, PostgresWebhookDeliveryStore, StorageInitError,
};
use super::set_push_http::HttpSetPushSender;
use super::stream_defaults::{UnavailableSetIssuer, UnavailableSetSigner};
use super::system_clock::SystemClock;
use super::webhook_http::{HttpWebhookSender, WebhookConfig};
use crate::audit_and_security::application::ports::{
	AdminAuthenticator, AlertQueries, AlertSink, AuditEventLog, AuditEventQueries,
	CentralEventQueries, ClientAuthenticator, ClientEligibility, ClientMembershipQuery, Clock,
	IpBlockQueries, IpBlockQuery, PendingSetStore, SetIssuer, SetPushSender, SetSigner,
	StreamAuditTrail, StreamQueries, UnitOfWork, WebhookDeliveryStore, WebhookSender,
};
use crate::audit_and_security::application::{
	ApprovedTypes, AuditRecorder, CentralCopySubscriber, CheckIpBlocked, ClientLifecycleSubscriber,
	ClientLifecycleTypes, DeliverPendingSets, DeliverPendingWebhooks, DetectionRules,
	DisableStream, EvaluateDetections, ExpireIpBlocks, ExpirePollSets, GenerateSignals, IssueSets,
	ListIpBlocks, ManageClientStream, PollSets, PurgeExpiredEvents, QueryAlerts, QueryAuditEvents,
	QueryCentralEvents, QueryStream, SetSigning, SignalRules, TransmitterMetadata, UnblockIp,
};
use crate::audit_and_security::domain::{ClientId, OriginContext};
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
	stream_queries: Arc<dyn StreamQueries>,
	pending_set_store: Arc<dyn PendingSetStore>,
	audit_queries: Arc<dyn AuditEventQueries>,
	audit_log: Arc<dyn AuditEventLog>,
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
	/// Consulta de la auditoría propia (US-022, FR-085).
	pub audit_queries: Arc<dyn AuditEventQueries>,
	/// Registro suelto de la auditoría propia, para los hechos que no son
	/// transaccionales (streams, SETs, webhook, consultas).
	pub audit_log: Arc<dyn AuditEventLog>,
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
	/// Lectura de streams SSF (US-012, US-013).
	pub stream_queries: Arc<dyn StreamQueries>,
	/// Autenticación del cliente receptor (decisión 14). Por defecto,
	/// cerrada: deniega todo hasta configurar clientes.
	pub client_authenticator: Arc<dyn ClientAuthenticator>,
	/// Elegibilidad del cliente (BR-012). Por defecto, ningún cliente.
	pub client_eligibility: Arc<dyn ClientEligibility>,
	/// SETs pendientes (firma con reintentos y, en T-06, entrega).
	pub pending_set_store: Arc<dyn PendingSetStore>,
	/// Envío push de SETs al endpoint del receptor (RFC 8935). Por defecto,
	/// el adaptador HTTP endurecido contra SSRF.
	pub set_push_sender: Arc<dyn SetPushSender>,
	/// Firma RS256 de los SETs por `key-management` (FR-049). Por defecto
	/// falla cerrado: los SETs quedan pendientes de firma y se reintentan.
	pub set_signer: Arc<dyn SetSigner>,
	/// Pertenencia usuario-cliente «al emitir» (BR-015). Por defecto vacía:
	/// provisional hasta que existan `consent-and-grants` y `authorization`.
	pub membership: Arc<dyn ClientMembershipQuery>,
	/// Tipos de evento de entrada que generan señales (decisión 13). Por
	/// defecto ninguno.
	pub signal_rules: SignalRules,
	/// Emisor de SETs de verificación propio (pruebas); por defecto, el real
	/// ([`IssueSets`]) cuando hay metadatos del transmisor.
	set_issuer_override: Option<Arc<dyn SetIssuer>>,
	/// Auditoría de streams y SETs: por defecto escribe en la auditoría
	/// propia ([`AuditRecorder`]), **tras confirmar** cada operación.
	pub stream_audit: Arc<dyn StreamAuditTrail>,
	/// Metadatos del transmisor SSF (`issuer` y `jwks_uri` por
	/// configuración, decisión 7). Sin ellos no hay contributor y las
	/// configuraciones de stream omiten `iss` y el endpoint de poll.
	pub transmitter: Option<TransmitterMetadata>,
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
			webhook_store: Arc::new(store.clone()),
			stream_queries: Arc::new(store.clone()),
			pending_set_store: Arc::new(store.clone()),
			audit_queries: Arc::new(store.clone()),
			audit_log: Arc::new(store),
		})
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(pool: PgPool) -> Self {
		Self::with_storage(Storage {
			unit_of_work: Arc::new(PostgresUnitOfWork::new(pool.clone())),
			queries: Arc::new(PostgresCentralEventQueries::new(pool.clone())),
			alert_queries: Arc::new(PostgresAlertQueries::new(pool.clone())),
			ip_block_queries: Arc::new(PostgresIpBlockQueries::new(pool.clone())),
			webhook_store: Arc::new(PostgresWebhookDeliveryStore::new(pool.clone())),
			stream_queries: Arc::new(PostgresStreamQueries::new(pool.clone())),
			pending_set_store: Arc::new(PostgresPendingSetStore::new(pool.clone())),
			audit_queries: Arc::new(PostgresAuditEvents::new(pool.clone())),
			audit_log: Arc::new(PostgresAuditEvents::new(pool)),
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
			audit_queries: storage.audit_queries,
			stream_audit: Arc::new(AuditRecorder::new(storage.audit_log.clone())),
			audit_log: storage.audit_log,
			clock: Arc::new(SystemClock),
			admin_authenticator: Arc::new(StaticTokenAdminAuthenticator::new(None)),
			alert_sink: Arc::new(NoopAlertSink),
			detection_rules: DetectionRules::documented(),
			stream_queries: storage.stream_queries,
			client_authenticator: Arc::new(StaticClientAuthenticator::closed()),
			client_eligibility: Arc::new(StaticClientEligibility::default()),
			pending_set_store: storage.pending_set_store,
			set_push_sender: Arc::new(HttpSetPushSender::new()),
			set_signer: Arc::new(UnavailableSetSigner),
			membership: Arc::new(StaticClientMembership::empty()),
			signal_rules: SignalRules::documented(),
			set_issuer_override: None,
			transmitter: None,
		}
	}

	/// Autentica la API de administración con el token estático
	/// `IDP_ADMIN_TOKEN` (adaptador provisional; desviación de FR-008). Sin
	/// token (`None` o vacío) la API deniega todo.
	pub fn with_admin_token(mut self, token: Option<&str>) -> Self {
		self.admin_authenticator = Arc::new(StaticTokenAdminAuthenticator::new(token));
		self
	}

	/// Autentica a los clientes receptores con una tabla fija
	/// `token → client_id` (adaptador provisional, decisión 14) y los declara
	/// elegibles. Sin entradas la API de streams deniega todo.
	pub fn with_ssf_clients(mut self, clients: Vec<(String, ClientId)>) -> Self {
		let eligibility = StaticClientEligibility::new(clients.iter().map(|(_, id)| id));
		self.client_authenticator = Arc::new(StaticClientAuthenticator::new(clients));
		self.client_eligibility = Arc::new(eligibility);
		self
	}

	/// Sustituye la autenticación del cliente receptor (la introspección de
	/// `authorization`, FR-037, y pruebas).
	pub fn with_client_authenticator(
		mut self,
		authenticator: Arc<dyn ClientAuthenticator>,
	) -> Self {
		self.client_authenticator = authenticator;
		self
	}

	/// Sustituye la elegibilidad de clientes (`client-registry` y pruebas).
	pub fn with_client_eligibility(mut self, eligibility: Arc<dyn ClientEligibility>) -> Self {
		self.client_eligibility = eligibility;
		self
	}

	/// Sustituye el emisor de SETs de verificación (pruebas).
	pub fn with_set_issuer(mut self, issuer: Arc<dyn SetIssuer>) -> Self {
		self.set_issuer_override = Some(issuer);
		self
	}

	/// Sustituye el envío push de SETs (pruebas).
	pub fn with_set_push_sender(mut self, sender: Arc<dyn SetPushSender>) -> Self {
		self.set_push_sender = sender;
		self
	}

	/// Conecta la firma RS256 de SETs (FR-049), p. ej. con
	/// [`KeyManagementSetSigner`](super::key_management_acl::KeyManagementSetSigner).
	pub fn with_set_signer(mut self, signer: Arc<dyn SetSigner>) -> Self {
		self.set_signer = signer;
		self
	}

	/// Sustituye la consulta de pertenencia (BR-015).
	pub fn with_membership(mut self, membership: Arc<dyn ClientMembershipQuery>) -> Self {
		self.membership = membership;
		self
	}

	/// Configura los tipos de evento de entrada que generan señales. Debe
	/// llamarse **antes** de `central_copy_subscriber`.
	pub fn with_signal_rules(mut self, rules: SignalRules) -> Self {
		self.signal_rules = rules;
		self
	}

	/// Sustituye la auditoría de streams (pruebas).
	pub fn with_stream_audit(mut self, audit: Arc<dyn StreamAuditTrail>) -> Self {
		self.stream_audit = audit;
		self
	}

	/// Configura los metadatos del transmisor SSF (decisión 7).
	pub fn with_transmitter(mut self, metadata: TransmitterMetadata) -> Self {
		self.transmitter = Some(metadata);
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
		let approved = ApprovedTypes::documented(origin)
			.with_extra(self.detection_rules.types_for(origin))
			.with_extra(self.signal_rules.types_for(origin));
		let subscriber = CentralCopySubscriber::new(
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
		);
		Arc::new(match self.generate_signals() {
			Some(signals) => subscriber.with_signals(Arc::new(signals)),
			None => subscriber,
		})
	}

	/// Firma de SETs pendientes con reintentos (BR-025). Quien arranque el
	/// proceso invoca [`SetSigning::run_once`] periódicamente (T-07).
	pub fn set_signing(&self) -> Arc<SetSigning> {
		Arc::new(SetSigning::new(
			self.pending_set_store.clone(),
			self.set_signer.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		))
	}

	/// Entrega push de SETs firmados (FR-058 a FR-060). Quien arranque el
	/// proceso invoca [`DeliverPendingSets::run_once`] periódicamente (T-07).
	pub fn deliver_pending_sets(&self) -> DeliverPendingSets {
		DeliverPendingSets::new(
			self.pending_set_store.clone(),
			self.stream_queries.clone(),
			self.set_push_sender.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		)
	}

	/// Barrido de SETs poll sin reconocer a los 7 días (FR-062). Quien
	/// arranque el proceso invoca [`ExpirePollSets::run_once`] periódicamente
	/// (T-07).
	pub fn expire_poll_sets(&self) -> ExpirePollSets {
		ExpirePollSets::new(
			self.pending_set_store.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		)
	}

	/// Poll de SETs por el cliente receptor (FR-061).
	pub fn poll_sets(&self) -> PollSets {
		PollSets::new(
			self.client_authenticator.clone(),
			self.client_eligibility.clone(),
			self.stream_queries.clone(),
			self.pending_set_store.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		)
	}

	/// Generación de señales; `None` sin metadatos del transmisor (el
	/// `issuer` es obligatorio en un SET): sin él no se genera ninguna.
	pub fn generate_signals(&self) -> Option<GenerateSignals> {
		let transmitter = self.transmitter.as_ref()?;
		Some(GenerateSignals::new(
			self.signal_rules.clone(),
			transmitter.issuer.clone(),
			self.membership.clone(),
			self.client_eligibility.clone(),
			self.set_signing(),
			self.stream_audit.clone(),
		))
	}

	/// Emisor de SETs de verificación (FR-045): el configurado o, con los
	/// metadatos del transmisor, el real; sin ellos falla cerrado.
	pub fn set_issuer(&self) -> Arc<dyn SetIssuer> {
		if let Some(issuer) = &self.set_issuer_override {
			return issuer.clone();
		}
		match &self.transmitter {
			Some(transmitter) => Arc::new(IssueSets::new(
				transmitter.issuer.clone(),
				self.unit_of_work.clone(),
				self.set_signing(),
				self.clock.clone(),
			)),
			None => Arc::new(UnavailableSetIssuer),
		}
	}

	pub fn query_central_events(&self) -> QueryCentralEvents {
		QueryCentralEvents::new(self.admin_authenticator.clone(), self.queries.clone())
	}

	/// Consulta de la auditoría propia; cada consulta se audita (FR-086).
	pub fn query_audit_events(&self) -> QueryAuditEvents {
		QueryAuditEvents::new(
			self.admin_authenticator.clone(),
			self.audit_queries.clone(),
			self.audit_log.clone(),
			self.clock.clone(),
		)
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

	pub fn manage_client_stream(&self) -> ManageClientStream {
		ManageClientStream::new(
			self.client_authenticator.clone(),
			self.client_eligibility.clone(),
			self.unit_of_work.clone(),
			self.stream_queries.clone(),
			self.set_issuer(),
			self.stream_audit.clone(),
			self.clock.clone(),
		)
	}

	pub fn query_stream(&self) -> QueryStream {
		QueryStream::new(
			self.admin_authenticator.clone(),
			self.stream_queries.clone(),
		)
	}

	pub fn disable_stream(&self) -> DisableStream {
		DisableStream::new(
			self.admin_authenticator.clone(),
			self.unit_of_work.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		)
	}

	/// Suscriptor de los avisos de ciclo de vida de `client-registry`
	/// (US-021). Quien arranque lo registra en el `SubscriberRegistry` de
	/// `client-registry` por cada tipo de `approved_types().sorted()`
	/// (T-07); `client-registry` aún no publica estos avisos.
	pub fn client_lifecycle_subscriber(
		&self,
		types: ClientLifecycleTypes,
	) -> Arc<ClientLifecycleSubscriber> {
		Arc::new(ClientLifecycleSubscriber::new(
			types,
			self.unit_of_work.clone(),
			self.stream_audit.clone(),
			self.clock.clone(),
		))
	}

	/// Aporte de este contexto a `/.well-known/ssf-configuration` (FR-036);
	/// `None` sin metadatos del transmisor. Registrarlo en `key-management`
	/// es T-07.
	pub fn discovery_contributor(&self) -> Option<AuditDiscoveryContributor> {
		self.transmitter.clone().map(AuditDiscoveryContributor::new)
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
			.with_audit(self.audit_log.clone())
		})
	}

	/// Cierre periódico de los bloqueos de IP expirados, con su auditoría.
	/// Quien arranque el proceso invoca [`ExpireIpBlocks::run_once`].
	pub fn expire_ip_blocks(&self) -> ExpireIpBlocks {
		ExpireIpBlocks::new(
			self.ip_block_queries.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	pub fn purge_expired_events(&self) -> PurgeExpiredEvents {
		PurgeExpiredEvents::new(self.unit_of_work.clone(), self.clock.clone())
	}

	/// Estado del router HTTP de este contexto.
	pub fn http_state(&self) -> AuditHttpState {
		AuditHttpState {
			query_events: Arc::new(self.query_central_events()),
			query_alerts: Arc::new(self.query_alerts()),
			query_audit: Arc::new(self.query_audit_events()),
			list_ip_blocks: Arc::new(self.list_ip_blocks()),
			unblock_ip: Arc::new(self.unblock_ip()),
			manage_stream: Arc::new(self.manage_client_stream()),
			poll_sets: Arc::new(self.poll_sets()),
			query_stream: Arc::new(self.query_stream()),
			disable_stream: Arc::new(self.disable_stream()),
			transmitter: self.transmitter.clone().map(Arc::new),
			max_body_bytes: DEFAULT_MAX_BODY_BYTES,
		}
	}
}
