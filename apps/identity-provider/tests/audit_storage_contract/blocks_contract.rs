//! Pruebas de contrato de los bloqueos de IP y de las entregas al webhook
//! (T-03). Reciben los puertos del backend (`Stores`): el mismo cuerpo corre
//! contra memoria y contra PostgreSQL.

use std::sync::Arc;

use identity_provider::audit_and_security::application::ports::{
	AlertFilter, BlockStateFilter, IpBlockFilter, PAGE_SIZE,
};
use identity_provider::audit_and_security::application::{
	ApprovedTypes, AuditAdminError, CentralCopySubscriber, DetectionRules, EvaluateDetections,
	UnblockIp,
};
use identity_provider::audit_and_security::domain::{
	Alert, BlockEndCause, ClientIp, IP_BLOCK_DURATION_SECS, IpBlock, IpBlockId,
	OperationalFailureKind, OriginContext, WebhookDelivery,
};
use identity_provider::audit_and_security::infrastructure::NoopAlertSink;
use identity_provider::audit_and_security::infrastructure::admin_auth::StaticTokenAdminAuthenticator;
use identity_provider::audit_and_security::infrastructure::memory::ManualClock;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use serde_json::json;

use super::backends::Stores;
use super::support::{alert_id, ip_subject, sub_n, threshold_alert, ts};

const IP: &str = "203.0.113.7";
const T0: i64 = 1_800_000_000;
const HOUR: i64 = IP_BLOCK_DURATION_SECS;
const TOKEN: &str = "token-de-administracion-0123456789";

fn rules() -> DetectionRules {
	DetectionRules::new(
		["login_failed"],
		["code_reuse"],
		[("rotation_failed", OperationalFailureKind::RotationFailure)],
	)
	.unwrap()
}

fn subscriber(
	stores: &Stores,
	clock: &Arc<ManualClock>,
	origin: OriginContext,
	webhook: bool,
) -> Arc<CentralCopySubscriber> {
	Arc::new(
		CentralCopySubscriber::new(
			origin,
			ApprovedTypes::documented(origin).with_extra(rules().types_for(origin)),
			stores.uow.clone(),
			clock.clone(),
		)
		.with_detection(
			Arc::new(EvaluateDetections::new(rules()).with_webhook_deliveries(webhook)),
			Arc::new(NoopAlertSink),
		),
	)
}

fn message(event_type: &str, payload: serde_json::Value, occurred_at: i64) -> OutboxMessage {
	OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: event_type.to_owned(),
			aggregate_type: "x".to_owned(),
			aggregate_id: "x".to_owned(),
			payload,
			occurred_at: ts(occurred_at),
		},
	)
}

/// 50 fallos desde `ip` contra 20 cuentas: el último cumple el umbral.
async fn fifty_failures(auth: &CentralCopySubscriber, ip: &str, at: i64) {
	for n in 0..50_u32 {
		let payload = json!({"sub": sub_n(n % 20), "ip": ip});
		auth.ingest(&message("login_failed", payload, at))
			.await
			.expect("ingesta");
	}
}

async fn blocks(stores: &Stores, filter: IpBlockFilter, now: i64) -> Vec<IpBlock> {
	stores
		.ip_blocks
		.search(&filter, 1, ts(now))
		.await
		.expect("consulta")
		.blocks
}

fn ip(raw: &str) -> ClientIp {
	ClientIp::parse(raw).expect("ip")
}

async fn alerts(stores: &Stores) -> Vec<Alert> {
	stores
		.alerts
		.search(&AlertFilter::default(), 1)
		.await
		.expect("consulta")
		.alerts
}

/// Guarda, en una transacción, la alerta `n` y un bloqueo de `ip` que arranca
/// en `at`.
async fn store_block(stores: &Stores, n: u64, ip_text: &str, at: i64) -> IpBlock {
	let alert = threshold_alert(n, ip_subject(ip_text), at);
	let id = IpBlockId::parse(&format!("00000000-0000-4000-8000-{:012x}", n + 0xb000)).unwrap();
	let block = IpBlock::start(id, ip(ip_text), alert.id().clone(), ts(at));
	let mut tx = stores.uow.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.ip_blocks().save(&block).await.unwrap();
	tx.commit().await.unwrap();
	block
}

// FR-023: solo «una IP, muchas cuentas» bloquea, por 1 hora, y el bloqueo
// nace con su alerta
pub async fn a_detection_blocks_the_ip_for_one_hour_and_nothing_else_does(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication, false);
	let keys = subscriber(stores, &clock, OriginContext::KeyManagement, false);
	// un fallo operativo y un reuso no bloquean a nadie
	keys.ingest(&message("rotation_failed", json!({"kid": "k-2026-12"}), T0))
		.await
		.unwrap();
	assert!(
		blocks(stores, IpBlockFilter::default(), T0)
			.await
			.is_empty()
	);
	// 49 fallos: sin alerta ni bloqueo
	for n in 0..49_u32 {
		let payload = json!({"sub": sub_n(n % 20), "ip": IP});
		auth.ingest(&message("login_failed", payload, T0))
			.await
			.unwrap();
	}
	assert!(
		blocks(stores, IpBlockFilter::default(), T0)
			.await
			.is_empty()
	);
	auth.ingest(&message(
		"login_failed",
		json!({"sub": sub_n(0), "ip": IP}),
		T0,
	))
	.await
	.unwrap();
	let found = blocks(stores, IpBlockFilter::default(), T0).await;
	assert_eq!(found.len(), 1);
	let block = &found[0];
	assert_eq!(block.ip(), &ip(IP));
	assert_eq!(block.started_at(), ts(T0));
	assert_eq!(block.expires_at(), ts(T0 + HOUR));
	assert!(block.ended().is_none());
	let ip_alert = alerts(stores)
		.await
		.into_iter()
		.find(|a| a.detection().as_str() == "ip_many_accounts")
		.expect("alerta de la IP");
	assert_eq!(block.alert_id(), ip_alert.id());
}

// FR-082, BR-024: una nueva alerta para una IP ya bloqueada reinicia el
// bloqueo para que expire 1 hora después de ella; sigue siendo un solo tramo
pub async fn a_new_alert_restarts_the_active_block(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication, false);
	fifty_failures(&auth, IP, T0).await;
	let later = T0 + 1_200; // pasada la deduplicación de 15 minutos
	clock.set(ts(later));
	fifty_failures(&auth, IP, later).await;
	assert_eq!(alerts(stores).await.len(), 2);
	let found = blocks(stores, IpBlockFilter::default(), later).await;
	assert_eq!(found.len(), 1, "{found:?}");
	assert_eq!(found[0].started_at(), ts(T0));
	assert_eq!(found[0].expires_at(), ts(later + HOUR));
	assert!(found[0].ended().is_none());
}

// FR-024: un bloqueo vencido no cuenta; la nueva alerta lo cierra como
// expirado (en su hora prevista) y abre otro tramo
pub async fn an_elapsed_block_is_closed_as_expired_and_a_new_one_starts(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication, false);
	fifty_failures(&auth, IP, T0).await;
	let later = T0 + HOUR + 100;
	clock.set(ts(later));
	fifty_failures(&auth, IP, later).await;
	let found = blocks(stores, IpBlockFilter::default(), later).await;
	assert_eq!(found.len(), 2, "{found:?}");
	// del más reciente al más antiguo
	assert_eq!(found[0].started_at(), ts(later));
	assert!(found[0].ended().is_none());
	let ended = found[1].ended().expect("el primero terminó");
	assert_eq!(ended.cause, BlockEndCause::Expired);
	assert_eq!(ended.at, ts(T0 + HOUR));
	let current = stores
		.ip_blocks
		.active_for(&ip(IP), ts(later))
		.await
		.unwrap();
	assert_eq!(current.as_ref().map(|b| b.id()), Some(found[0].id()));
}

// FR-023 + ADR-004: la alerta y su bloqueo nacen juntos o no nacen
pub async fn a_dropped_transaction_discards_the_alert_and_its_block(stores: &Stores) {
	let alert = threshold_alert(1, ip_subject(IP), T0);
	let id = IpBlockId::parse("00000000-0000-4000-8000-00000000b001").unwrap();
	{
		let mut tx = stores.uow.begin().await.unwrap();
		tx.alerts().insert(&alert).await.unwrap();
		tx.ip_blocks()
			.save(&IpBlock::start(id, ip(IP), alert.id().clone(), ts(T0)))
			.await
			.unwrap();
		// sin `commit`
	}
	assert!(
		blocks(stores, IpBlockFilter::default(), T0)
			.await
			.is_empty()
	);
	assert!(alerts(stores).await.is_empty());
}

// FR-025: solo el bloqueo vigente responde; el vencido y el desbloqueado no
pub async fn active_for_sees_only_the_current_block(stores: &Stores) {
	store_block(stores, 1, IP, T0).await;
	store_block(stores, 2, "198.51.100.9", T0).await;
	let query = |ip_text: &'static str, now: i64| {
		let queries = stores.ip_blocks.clone();
		async move { queries.active_for(&ip(ip_text), ts(now)).await.unwrap() }
	};
	assert!(query(IP, T0).await.is_some());
	assert_eq!(
		query(IP, T0 + HOUR - 1)
			.await
			.unwrap()
			.remaining_secs(ts(T0 + HOUR - 1)),
		Some(1)
	);
	// a la hora exacta ya expiró
	assert!(query(IP, T0 + HOUR).await.is_none());
	assert!(query("192.0.2.1", T0).await.is_none());
	// IPv4 mapeada y simple son la misma IP
	assert!(
		stores
			.ip_blocks
			.active_for(&ip("::ffff:203.0.113.7"), ts(T0))
			.await
			.unwrap()
			.is_some()
	);
}

// FR-026: filtros por IP y por vigente/histórico, orden y páginas de 100
pub async fn block_listing_filters_orders_and_pages(stores: &Stores) {
	// 1: vencido, 2: vigente, 3: desbloqueado, 4: vigente de otra IP
	store_block(stores, 1, IP, T0 - 2 * HOUR).await;
	store_block(stores, 2, "198.51.100.9", T0 - 100).await;
	store_block(stores, 3, "192.0.2.77", T0 - 50).await;
	store_block(stores, 4, "192.0.2.88", T0 - 10).await;
	let unblock = unblock_use_case(stores, T0);
	unblock.handle(Some(&bearer()), "192.0.2.77").await.unwrap();
	let all = blocks(stores, IpBlockFilter::default(), T0).await;
	let order: Vec<_> = all.iter().map(|b| b.ip().to_string()).collect();
	assert_eq!(
		order,
		["192.0.2.88", "192.0.2.77", "198.51.100.9", IP],
		"más reciente primero"
	);
	let active = blocks(
		stores,
		IpBlockFilter {
			ip: None,
			state: Some(BlockStateFilter::Active),
		},
		T0,
	)
	.await;
	let active_ips: Vec<_> = active.iter().map(|b| b.ip().to_string()).collect();
	assert_eq!(active_ips, ["192.0.2.88", "198.51.100.9"]);
	let historical = blocks(
		stores,
		IpBlockFilter {
			ip: None,
			state: Some(BlockStateFilter::Historical),
		},
		T0,
	)
	.await;
	let historical_ips: Vec<_> = historical.iter().map(|b| b.ip().to_string()).collect();
	assert_eq!(historical_ips, ["192.0.2.77", IP]);
	let by_ip = blocks(
		stores,
		IpBlockFilter {
			ip: Some(ip("198.51.100.9")),
			state: Some(BlockStateFilter::Active),
		},
		T0,
	)
	.await;
	assert_eq!(by_ip.len(), 1);
	let none = blocks(
		stores,
		IpBlockFilter {
			ip: Some(ip("198.51.100.9")),
			state: Some(BlockStateFilter::Historical),
		},
		T0,
	)
	.await;
	assert!(none.is_empty());
	// páginas de 100: 101 bloqueos
	for n in 0..=PAGE_SIZE as u64 {
		let address = format!("10.1.{}.{}", n / 200, n % 200 + 1);
		store_block(stores, 100 + n, &address, T0 - 5_000 - n as i64).await;
	}
	let first = stores
		.ip_blocks
		.search(&IpBlockFilter::default(), 1, ts(T0))
		.await
		.unwrap();
	assert_eq!(first.blocks.len(), PAGE_SIZE);
	assert!(first.has_more);
	let second = stores
		.ip_blocks
		.search(&IpBlockFilter::default(), 2, ts(T0))
		.await
		.unwrap();
	assert_eq!(second.blocks.len(), 4 + 1);
	assert!(!second.has_more);
}

fn bearer() -> String {
	format!("Bearer {TOKEN}")
}

fn unblock_use_case(stores: &Stores, now: i64) -> UnblockIp {
	UnblockIp::new(
		Arc::new(StaticTokenAdminAuthenticator::new(Some(TOKEN))),
		stores.uow.clone(),
		Arc::new(ManualClock::new(ts(now))),
	)
}

// FR-027: desbloquear termina el bloqueo vigente; sin bloqueo vigente (o
// ya terminado), `not_found`; IP mal formada, `invalid_request`
pub async fn unblocking_ends_the_block_and_a_second_unblock_is_not_found(stores: &Stores) {
	store_block(stores, 1, IP, T0 - 10).await;
	store_block(stores, 2, "198.51.100.9", T0 - 2 * HOUR).await;
	let unblock = unblock_use_case(stores, T0);
	unblock.handle(Some(&bearer()), IP).await.unwrap();
	let ended = blocks(
		stores,
		IpBlockFilter {
			ip: Some(ip(IP)),
			state: None,
		},
		T0,
	)
	.await[0]
		.ended()
		.expect("terminado");
	assert_eq!((ended.at, ended.cause), (ts(T0), BlockEndCause::Unblocked));
	assert!(
		stores
			.ip_blocks
			.active_for(&ip(IP), ts(T0))
			.await
			.unwrap()
			.is_none()
	);
	assert_eq!(
		unblock.handle(Some(&bearer()), IP).await,
		Err(AuditAdminError::NotFound)
	);
	// vencido sin cerrar: nada que desbloquear, pero queda cerrado
	// como expirado
	assert_eq!(
		unblock.handle(Some(&bearer()), "198.51.100.9").await,
		Err(AuditAdminError::NotFound)
	);
	let expired = blocks(
		stores,
		IpBlockFilter {
			ip: Some(ip("198.51.100.9")),
			state: None,
		},
		T0,
	)
	.await[0]
		.ended()
		.expect("cerrado");
	assert_eq!(expired.cause, BlockEndCause::Expired);
	assert_eq!(
		unblock.handle(Some(&bearer()), "192.0.2.200").await,
		Err(AuditAdminError::NotFound)
	);
	assert!(matches!(
		unblock.handle(Some(&bearer()), "no-es-ip").await,
		Err(AuditAdminError::InvalidRequest(_))
	));
	assert_eq!(
		unblock.handle(None, IP).await,
		Err(AuditAdminError::Unauthenticated)
	);
}

// SPEC sección 13: el primero que termina el bloqueo gana; el otro `not_found`
pub async fn concurrent_unblocks_end_the_block_once(stores: &Stores) {
	store_block(stores, 1, IP, T0 - 10).await;
	let unblock = Arc::new(unblock_use_case(stores, T0));
	let mut tasks = tokio::task::JoinSet::new();
	for _ in 0..6 {
		let unblock = Arc::clone(&unblock);
		tasks.spawn(async move { unblock.handle(Some(&bearer()), IP).await });
	}
	let mut ok = 0;
	let mut not_found = 0;
	while let Some(result) = tasks.join_next().await {
		match result.unwrap() {
			Ok(()) => ok += 1,
			Err(AuditAdminError::NotFound) => not_found += 1,
			other => panic!("resultado inesperado: {other:?}"),
		}
	}
	assert_eq!((ok, not_found), (1, 5));
}

// FR-018, FR-022: sin webhook configurado no se crea entrega y la alerta
// sigue en la consulta
pub async fn no_webhook_configured_creates_no_delivery(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication, false);
	fifty_failures(&auth, IP, T0).await;
	let found = alerts(stores).await;
	assert_eq!(found.len(), 1);
	assert!(stores.webhooks.find(found[0].id()).await.unwrap().is_none());
	assert!(
		stores
			.webhooks
			.claim_due(ts(T0 + 1_000), 10)
			.await
			.unwrap()
			.is_empty()
	);
}

// FR-018, FR-074, FR-075: la entrega nace con la alerta, con su cuerpo
pub async fn a_configured_webhook_leaves_one_pending_delivery_with_the_alert(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication, true);
	let keys = subscriber(stores, &clock, OriginContext::KeyManagement, true);
	fifty_failures(&auth, IP, T0).await;
	keys.ingest(&message("rotation_failed", json!({"kid": "k-2026-12"}), T0))
		.await
		.unwrap();
	// un duplicado no crea otra entrega
	let rotation = message("rotation_failed", json!({"kid": "k-2026-12"}), T0);
	keys.ingest(&rotation).await.unwrap();
	keys.ingest(&rotation).await.unwrap();
	let found = alerts(stores).await;
	assert_eq!(found.len(), 3);
	for alert in &found {
		let delivery = stores
			.webhooks
			.find(alert.id())
			.await
			.unwrap()
			.expect("una entrega por alerta");
		assert_eq!(delivery.failed_attempts(), 0);
		assert!(delivery.delivered_at().is_none());
		let body: serde_json::Value = serde_json::from_str(delivery.body()).unwrap();
		assert_eq!(body["id"], alert.id().as_str());
		assert_eq!(body["type"], alert.webhook_type().expect("tipo").as_str());
	}
	let ip_alert = found
		.iter()
		.find(|a| a.detection().as_str() == "ip_many_accounts")
		.unwrap();
	let body: serde_json::Value = serde_json::from_str(
		stores
			.webhooks
			.find(ip_alert.id())
			.await
			.unwrap()
			.unwrap()
			.body(),
	)
	.unwrap();
	assert_eq!(body["subject"], json!({"ip": IP}));
	assert!(body["window_start"].as_str().unwrap().ends_with('Z'));
	assert!(body["occurred_at"].as_str().unwrap().ends_with('Z'));
}

async fn pending_delivery(stores: &Stores, n: u64, at: i64) -> WebhookDelivery {
	let alert = threshold_alert(n, ip_subject(IP), at);
	let delivery =
		WebhookDelivery::pending(alert.id().clone(), format!(r#"{{"id":"{n}"}}"#), ts(at)).unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.webhook_deliveries().insert(&delivery).await.unwrap();
	tx.commit().await.unwrap();
	delivery
}

// Dos ejecutores no envían la misma alerta a la vez; si uno muere, otro la
// retoma al vencer el arrendamiento
pub async fn claiming_leases_each_delivery_to_one_runner(stores: &Stores) {
	pending_delivery(stores, 1, T0).await;
	pending_delivery(stores, 2, T0 + 1).await;
	// aún no es debida la segunda
	let first = stores.webhooks.claim_due(ts(T0), 10).await.unwrap();
	assert_eq!(first.len(), 1);
	assert_eq!(first[0].alert_id(), &alert_id(1));
	assert!(
		stores
			.webhooks
			.claim_due(ts(T0), 10)
			.await
			.unwrap()
			.is_empty()
	);
	let second = stores.webhooks.claim_due(ts(T0 + 1), 10).await.unwrap();
	assert_eq!(second.len(), 1);
	assert_eq!(second[0].alert_id(), &alert_id(2));
	// el ejecutor murió sin anotar: tras el arrendamiento se retoma
	let lease = identity_provider::audit_and_security::domain::WEBHOOK_LEASE_SECS;
	let retaken = stores.webhooks.claim_due(ts(T0 + lease), 10).await.unwrap();
	assert_eq!(retaken.len(), 1);
	assert_eq!(retaken[0].alert_id(), &alert_id(1));
	// límite por pasada
	pending_delivery(stores, 3, T0 + 100).await;
	pending_delivery(stores, 4, T0 + 100).await;
	assert_eq!(
		stores
			.webhooks
			.claim_due(ts(T0 + 100), 1)
			.await
			.unwrap()
			.len(),
		1
	);
}

// FR-021, FR-076: 1 s, 2 s, 4 s… hasta 5 min, sin límite de intentos; el
// resultado de cada intento persiste
pub async fn failures_back_off_from_one_second_to_five_minutes_without_limit(stores: &Stores) {
	pending_delivery(stores, 1, T0).await;
	let mut now = T0;
	let mut expected = Vec::new();
	for _ in 0..14 {
		let mut claimed = stores.webhooks.claim_due(ts(now), 10).await.unwrap();
		assert_eq!(claimed.len(), 1, "debida en {now}");
		let mut delivery = claimed.remove(0);
		delivery.record_failure(ts(now)).unwrap();
		stores.webhooks.save_outcome(&delivery).await.unwrap();
		expected.push(delivery.next_attempt_at().epoch_secs() - now);
		// antes de su hora no se toma
		let early = delivery.next_attempt_at().epoch_secs() - 1;
		assert!(
			stores
				.webhooks
				.claim_due(ts(early), 10)
				.await
				.unwrap()
				.is_empty()
		);
		now = delivery.next_attempt_at().epoch_secs();
	}
	assert_eq!(
		expected,
		[1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300, 300, 300]
	);
	let stored = stores.webhooks.find(&alert_id(1)).await.unwrap().unwrap();
	assert_eq!(stored.failed_attempts(), 14);
	assert!(stored.delivered_at().is_none());
}

// BR-021: un 2xx confirma y esa entrega no vuelve a tomarse
pub async fn a_confirmed_delivery_is_never_sent_again(stores: &Stores) {
	pending_delivery(stores, 1, T0).await;
	let mut delivery = stores
		.webhooks
		.claim_due(ts(T0), 10)
		.await
		.unwrap()
		.remove(0);
	delivery.confirm(ts(T0 + 2)).unwrap();
	stores.webhooks.save_outcome(&delivery).await.unwrap();
	assert!(
		stores
			.webhooks
			.claim_due(ts(T0 + 10_000), 10)
			.await
			.unwrap()
			.is_empty()
	);
	let stored = stores.webhooks.find(&alert_id(1)).await.unwrap().unwrap();
	assert_eq!(stored.delivered_at(), Some(ts(T0 + 2)));
	assert_eq!(stored.body(), r#"{"id":"1"}"#);
}
