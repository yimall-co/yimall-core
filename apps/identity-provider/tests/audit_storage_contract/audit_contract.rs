//! Pruebas de contrato de la auditoría propia (T-07, US-022, FR-068, FR-069,
//! FR-085, BR-019, NFR-007). Reciben los puertos del backend (`Stores`): el
//! mismo cuerpo corre contra memoria y contra PostgreSQL.

use std::sync::Arc;

use identity_provider::audit_and_security::application::ports::{
	AuditEventFilter, IpBlockFilter, PAGE_SIZE,
};
use identity_provider::audit_and_security::application::{
	ApprovedTypes, AuditAdminError, CentralCopySubscriber, DetectionRules, EvaluateDetections,
	ExpireIpBlocks, UnblockIp,
};
use identity_provider::audit_and_security::domain::{
	AdministratorId, AlertId, AuditEvent, AuditEventKind, ClientId, ClientIp, EventActor,
	IP_BLOCK_DURATION_SECS, IpBlock, IpBlockId, Jti, NewAuditEvent, OperationalFailureKind,
	OriginContext,
};
use identity_provider::audit_and_security::infrastructure::NoopAlertSink;
use identity_provider::audit_and_security::infrastructure::admin_auth::StaticTokenAdminAuthenticator;
use identity_provider::audit_and_security::infrastructure::memory::ManualClock;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use serde_json::json;

use super::backends::Stores;
use super::support::{alert_id, ip_subject, sub_n, threshold_alert, ts};

const IP: &str = "203.0.113.7";
const OTHER_IP: &str = "198.51.100.9";
const T0: i64 = 1_800_000_000;
const HOUR: i64 = IP_BLOCK_DURATION_SECS;
const TOKEN: &str = "token-de-administracion-0123456789";

fn ip(raw: &str) -> ClientIp {
	ClientIp::parse(raw).expect("ip")
}

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).expect("client_id")
}

fn admin() -> AdministratorId {
	AdministratorId::parse("admin-1").expect("admin")
}

fn new_event(kind: AuditEventKind, at: i64) -> NewAuditEvent {
	NewAuditEvent::of(kind, ts(at))
}

fn build(new: NewAuditEvent) -> AuditEvent {
	AuditEvent::new(new).expect("evento")
}

/// Evento de stream de `client_id` en `at`.
fn stream_event(kind: AuditEventKind, client_id: &str, at: i64) -> AuditEvent {
	build(NewAuditEvent {
		client_id: Some(client(client_id)),
		..new_event(kind, at)
	})
}

fn ip_event(kind: AuditEventKind, ip_text: &str, at: i64) -> AuditEvent {
	build(NewAuditEvent {
		ip: Some(ip(ip_text)),
		..new_event(kind, at)
	})
}

async fn everything(stores: &Stores) -> Vec<AuditEvent> {
	stores
		.audit
		.search(&AuditEventFilter::default(), 1)
		.await
		.expect("consulta")
		.events
}

async fn kinds(stores: &Stores) -> Vec<AuditEventKind> {
	everything(stores)
		.await
		.iter()
		.map(AuditEvent::kind)
		.collect()
}

fn rules() -> DetectionRules {
	DetectionRules::new(
		["login_failed"],
		Vec::<&str>::new(),
		Vec::<(&str, OperationalFailureKind)>::new(),
	)
	.unwrap()
}

fn subscriber(stores: &Stores, clock: &Arc<ManualClock>) -> CentralCopySubscriber {
	let origin = OriginContext::Authentication;
	CentralCopySubscriber::new(
		origin,
		ApprovedTypes::documented(origin).with_extra(rules().types_for(origin)),
		stores.uow.clone(),
		clock.clone(),
	)
	.with_detection(
		Arc::new(EvaluateDetections::new(rules())),
		Arc::new(NoopAlertSink),
	)
}

fn login_failed(n: u32, ip_text: &str, at: i64) -> OutboxMessage {
	OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "login_failed".to_owned(),
			aggregate_type: "login".to_owned(),
			aggregate_id: "x".to_owned(),
			payload: json!({"sub": sub_n(n % 20), "ip": ip_text}),
			occurred_at: ts(at),
		},
	)
}

/// 50 fallos desde `ip_text` contra 20 cuentas: el último cumple el umbral.
async fn fifty_failures(subscriber: &CentralCopySubscriber, ip_text: &str, at: i64) {
	for n in 0..50 {
		subscriber
			.ingest(&login_failed(n, ip_text, at))
			.await
			.expect("ingesta");
	}
}

/// Guarda, en una transacción, la alerta `n` y un bloqueo de `ip_text` que
/// arranca en `at` (sin auditoría: es el estado previo de la prueba).
async fn store_block(stores: &Stores, n: u64, ip_text: &str, at: i64) {
	let alert = threshold_alert(n, ip_subject(ip_text), at);
	let id = IpBlockId::parse(&format!("00000000-0000-4000-8000-{:012x}", n + 0xb000)).unwrap();
	let block = IpBlock::start(id, ip(ip_text), alert.id().clone(), ts(at));
	let mut tx = stores.uow.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.ip_blocks().save(&block).await.unwrap();
	tx.commit().await.unwrap();
}

// FR-069: cada forma de evento (con y sin actor, con cada identificador)
// vuelve tal como se guardó
pub async fn audit_events_round_trip_with_every_shape(stores: &Stores) {
	let alert = alert_id(1);
	let events = vec![
		build(NewAuditEvent {
			alert_id: Some(alert.clone()),
			..new_event(AuditEventKind::AlertCreated, 1_000)
		}),
		build(NewAuditEvent {
			alert_id: Some(alert.clone()),
			ip: Some(ip(IP)),
			..new_event(AuditEventKind::IpBlocked, 1_001)
		}),
		build(NewAuditEvent {
			ip: Some(ip("::ffff:203.0.113.7")),
			actor: Some(EventActor::Administrator(admin())),
			..new_event(AuditEventKind::IpUnblocked, 1_002)
		}),
		build(NewAuditEvent {
			client_id: Some(client("app-fletes")),
			actor: Some(EventActor::Client(client("app-fletes"))),
			..new_event(AuditEventKind::StreamCreated, 1_003)
		}),
		build(NewAuditEvent {
			client_id: Some(client("app-fletes")),
			actor: Some(EventActor::context("client-registry").unwrap()),
			..new_event(AuditEventKind::StreamPaused, 1_004)
		}),
		build(NewAuditEvent {
			client_id: Some(client("app-fletes")),
			jti: Some(Jti::parse("s-1").unwrap()),
			..new_event(AuditEventKind::SetDelivered, 1_005)
		}),
		build(NewAuditEvent {
			actor: Some(EventActor::Administrator(admin())),
			..new_event(AuditEventKind::AuditQueried, 1_006)
		}),
	];
	for event in &events {
		stores.audit_log.append(event).await.expect("registrar");
	}
	let mut read = everything(stores).await;
	read.reverse();
	assert_eq!(read, events);
	// la IP mapeada se normaliza
	assert_eq!(read[2].ip().unwrap().to_string(), IP);
}

// BR-019: cada tipo de la lista cerrada se guarda y se lee de vuelta
pub async fn every_audit_kind_can_be_stored_and_read_back(stores: &Stores) {
	let mut expected = Vec::new();
	for (index, kind) in AuditEventKind::ALL.into_iter().enumerate() {
		let at = 2_000 + i64::try_from(index).unwrap();
		let mut new = new_event(kind, at);
		match kind {
			AuditEventKind::AlertCreated
			| AuditEventKind::WebhookFailed
			| AuditEventKind::WebhookConfirmed => new.alert_id = Some(alert_id(7)),
			AuditEventKind::IpBlocked
			| AuditEventKind::IpUnblocked
			| AuditEventKind::IpBlockExpired => new.ip = Some(ip(IP)),
			AuditEventKind::AuditQueried => {
				new.actor = Some(EventActor::Administrator(admin()));
			}
			AuditEventKind::StreamCreated
			| AuditEventKind::StreamUpdated
			| AuditEventKind::StreamDeleted
			| AuditEventKind::StreamPaused
			| AuditEventKind::StreamResumed
			| AuditEventKind::StreamDisabled
			| AuditEventKind::StreamVerified => new.client_id = Some(client("app-fletes")),
			_ => {
				new.client_id = Some(client("app-fletes"));
				new.jti = Some(Jti::parse("s-1").unwrap());
			}
		}
		stores
			.audit_log
			.append(&build(new))
			.await
			.expect("registrar");
		expected.push(kind);
	}
	expected.reverse();
	assert_eq!(kinds(stores).await, expected);
}

// FR-085: más reciente primero; a igual instante, el último registrado
pub async fn audit_events_are_ordered_newest_first_then_latest_registered(stores: &Stores) {
	let first = stream_event(AuditEventKind::StreamCreated, "a", 500);
	let tie_first = stream_event(AuditEventKind::StreamUpdated, "a", 900);
	let tie_second = stream_event(AuditEventKind::StreamDeleted, "a", 900);
	let newest = stream_event(AuditEventKind::StreamVerified, "a", 1_200);
	for event in [&first, &tie_first, &tie_second, &newest] {
		stores.audit_log.append(event).await.unwrap();
	}
	assert_eq!(
		everything(stores).await,
		vec![newest, tie_second, tie_first, first]
	);
}

// FR-085: cada filtro por separado
pub async fn each_audit_filter_selects_only_matching_events(stores: &Stores) {
	let events = [
		stream_event(AuditEventKind::StreamCreated, "app-fletes", 1_000),
		stream_event(AuditEventKind::StreamCreated, "app-rutas", 1_100),
		ip_event(AuditEventKind::IpBlocked, IP, 1_200),
		ip_event(AuditEventKind::IpUnblocked, OTHER_IP, 1_300),
		build(NewAuditEvent {
			actor: Some(EventActor::Administrator(admin())),
			..new_event(AuditEventKind::AuditQueried, 1_400)
		}),
	];
	for event in &events {
		stores.audit_log.append(event).await.unwrap();
	}
	let search = |filter: AuditEventFilter| {
		let audit = stores.audit.clone();
		async move { audit.search(&filter, 1).await.unwrap().events }
	};
	let by_type = search(AuditEventFilter {
		kind: Some(AuditEventKind::StreamCreated),
		..Default::default()
	})
	.await;
	assert_eq!(by_type.len(), 2);
	let by_client = search(AuditEventFilter {
		client_id: Some(client("app-rutas")),
		..Default::default()
	})
	.await;
	assert_eq!(by_client, vec![events[1].clone()]);
	let by_ip = search(AuditEventFilter {
		ip: Some(ip(IP)),
		..Default::default()
	})
	.await;
	assert_eq!(by_ip, vec![events[2].clone()]);
	let by_range = search(AuditEventFilter {
		from: Some(ts(1_100)),
		to: Some(ts(1_300)),
		..Default::default()
	})
	.await;
	assert_eq!(by_range.len(), 3, "extremos incluidos");
	assert!(
		search(AuditEventFilter {
			client_id: Some(client("nadie")),
			..Default::default()
		})
		.await
		.is_empty()
	);
}

// FR-085: los filtros se combinan (todos deben cumplirse)
pub async fn audit_filters_combine_and_the_range_is_inclusive(stores: &Stores) {
	let events = [
		stream_event(AuditEventKind::StreamCreated, "app-fletes", 1_000),
		stream_event(AuditEventKind::StreamDeleted, "app-fletes", 2_000),
		stream_event(AuditEventKind::StreamCreated, "app-rutas", 2_000),
		stream_event(AuditEventKind::StreamCreated, "app-fletes", 3_000),
	];
	for event in &events {
		stores.audit_log.append(event).await.unwrap();
	}
	let found = stores
		.audit
		.search(
			&AuditEventFilter {
				kind: Some(AuditEventKind::StreamCreated),
				client_id: Some(client("app-fletes")),
				from: Some(ts(1_000)),
				to: Some(ts(2_999)),
				..Default::default()
			},
			1,
		)
		.await
		.unwrap()
		.events;
	assert_eq!(found, vec![events[0].clone()]);
	// rango invertido: vacío
	let inverted = stores
		.audit
		.search(
			&AuditEventFilter {
				from: Some(ts(5_000)),
				to: Some(ts(1_000)),
				..Default::default()
			},
			1,
		)
		.await
		.unwrap();
	assert!(inverted.events.is_empty() && !inverted.has_more);
}

// FR-085: páginas de 100 y `has_more` por la fila 101
pub async fn audit_pages_hold_one_hundred_and_report_more(stores: &Stores) {
	for n in 0..=i64::try_from(PAGE_SIZE).unwrap() + 49 {
		stores
			.audit_log
			.append(&stream_event(
				AuditEventKind::StreamUpdated,
				"app-fletes",
				n,
			))
			.await
			.unwrap();
	}
	let first = stores
		.audit
		.search(&AuditEventFilter::default(), 1)
		.await
		.unwrap();
	assert_eq!(first.events.len(), PAGE_SIZE);
	assert!(first.has_more);
	assert_eq!(first.events[0].at(), ts(149));
	let second = stores
		.audit
		.search(&AuditEventFilter::default(), 2)
		.await
		.unwrap();
	assert_eq!(second.events.len(), 50);
	assert!(!second.has_more);
	assert_eq!(second.events[49].at(), ts(0));
	let beyond = stores
		.audit
		.search(&AuditEventFilter::default(), 3)
		.await
		.unwrap();
	assert!(beyond.events.is_empty() && !beyond.has_more);
}

// BR-019: el evento transaccional vive o muere con el hecho
pub async fn a_transactional_event_commits_or_drops_with_its_fact(stores: &Stores) {
	let alert = threshold_alert(1, ip_subject(IP), T0);
	let event = build(NewAuditEvent {
		alert_id: Some(alert.id().clone()),
		..new_event(AuditEventKind::AlertCreated, T0)
	});
	{
		let mut tx = stores.uow.begin().await.unwrap();
		tx.alerts().insert(&alert).await.unwrap();
		tx.audit_events().append(&event).await.unwrap();
		// se suelta sin confirmar
	}
	assert!(everything(stores).await.is_empty());
	let mut tx = stores.uow.begin().await.unwrap();
	tx.alerts().insert(&alert).await.unwrap();
	tx.audit_events().append(&event).await.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(everything(stores).await, vec![event]);
}

// FR-068: una detección deja «alerta creada» e «IP bloqueada» (con la alerta
// que la originó), en la misma transacción que la copia; un duplicado no
// repite nada
pub async fn a_detection_audits_the_alert_and_the_block_in_its_transaction(stores: &Stores) {
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock);
	for n in 0..49 {
		auth.ingest(&login_failed(n, IP, T0)).await.unwrap();
	}
	assert!(everything(stores).await.is_empty());
	let triggering = login_failed(0, IP, T0);
	auth.ingest(&triggering).await.unwrap();
	auth.ingest(&triggering).await.unwrap();
	let events = everything(stores).await;
	assert_eq!(
		events.iter().map(AuditEvent::kind).collect::<Vec<_>>(),
		[AuditEventKind::IpBlocked, AuditEventKind::AlertCreated]
	);
	let alerts = stores
		.alerts
		.search(&Default::default(), 1)
		.await
		.unwrap()
		.alerts;
	assert_eq!(alerts.len(), 1);
	let alert_ref: &AlertId = alerts[0].id();
	assert_eq!(events[1].alert_id(), Some(alert_ref));
	assert_eq!(events[0].alert_id(), Some(alert_ref));
	assert_eq!(events[0].ip().unwrap().to_string(), IP);
	assert!(
		events
			.iter()
			.all(|e| e.actor().is_none() && e.at() == ts(T0))
	);
	// una nueva alerta con el bloqueo vigente lo reinicia: otro «IP bloqueada»
	clock.set(ts(T0 + 2_000));
	for n in 0..50 {
		auth.ingest(&login_failed(n, IP, T0 + 2_000)).await.unwrap();
	}
	let after = kinds(stores).await;
	assert_eq!(
		after
			.iter()
			.filter(|k| **k == AuditEventKind::IpBlocked)
			.count(),
		2
	);
	assert_eq!(
		after
			.iter()
			.filter(|k| **k == AuditEventKind::AlertCreated)
			.count(),
		2
	);
}

// FR-068: un bloqueo vencido que una alerta nueva encuentra abierto se
// cierra como expirado (auditado en el instante de su expiración) y arranca
// otro
pub async fn a_new_alert_over_an_elapsed_block_audits_the_expiry_and_the_new_block(
	stores: &Stores,
) {
	store_block(stores, 1, IP, T0 - HOUR - 600).await;
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let auth = subscriber(stores, &clock);
	fifty_failures(&auth, IP, T0).await;
	let events = everything(stores).await;
	let expired: Vec<&AuditEvent> = events
		.iter()
		.filter(|e| e.kind() == AuditEventKind::IpBlockExpired)
		.collect();
	assert_eq!(expired.len(), 1);
	assert_eq!(expired[0].at(), ts(T0 - 600), "instante de la expiración");
	assert_eq!(expired[0].ip().unwrap().to_string(), IP);
	assert_eq!(
		events
			.iter()
			.filter(|e| e.kind() == AuditEventKind::IpBlocked)
			.count(),
		1
	);
}

// FR-027, FR-068: el desbloqueo deja «IP desbloqueada» con el administrador
// como actor, en la misma transacción
pub async fn unblocking_audits_the_administrator_and_a_second_unblock_does_not(stores: &Stores) {
	store_block(stores, 1, IP, T0 - 60).await;
	let clock = Arc::new(ManualClock::new(ts(T0)));
	let unblock = UnblockIp::new(
		Arc::new(StaticTokenAdminAuthenticator::new(Some(TOKEN))),
		stores.uow.clone(),
		clock,
	);
	let bearer = format!("Bearer {TOKEN}");
	unblock.handle(Some(&bearer), IP).await.expect("desbloqueo");
	assert_eq!(
		unblock.handle(Some(&bearer), IP).await,
		Err(AuditAdminError::NotFound)
	);
	let events = everything(stores).await;
	assert_eq!(events.len(), 1);
	assert_eq!(events[0].kind(), AuditEventKind::IpUnblocked);
	assert_eq!(events[0].at(), ts(T0));
	assert_eq!(events[0].ip().unwrap().to_string(), IP);
	assert!(matches!(
		events[0].actor(),
		Some(EventActor::Administrator(_))
	));
	// un desbloqueo rechazado (sin credencial) no audita nada
	store_block(stores, 2, OTHER_IP, T0 - 60).await;
	assert!(unblock.handle(None, OTHER_IP).await.is_err());
	assert_eq!(everything(stores).await.len(), 1);
}

fn expiry(stores: &Stores, clock: &Arc<ManualClock>) -> ExpireIpBlocks {
	ExpireIpBlocks::new(stores.ip_blocks.clone(), stores.uow.clone(), clock.clone())
}

// FR-024, FR-068: el cierre periódico registra el fin por expiración una
// sola vez, en el instante de la expiración, y deja la IP como histórica
pub async fn the_expiry_pass_closes_elapsed_blocks_and_audits_each_once(stores: &Stores) {
	store_block(stores, 1, IP, T0).await;
	store_block(stores, 2, OTHER_IP, T0 + 100).await;
	let clock = Arc::new(ManualClock::new(ts(T0 + HOUR - 1)));
	let job = expiry(stores, &clock);
	// nada expirado todavía
	assert_eq!(job.run_once(10).await.unwrap(), 0);
	assert!(everything(stores).await.is_empty());
	// a la hora exacta expira el primero
	clock.set(ts(T0 + HOUR));
	assert_eq!(job.run_once(10).await.unwrap(), 1);
	// una pasada repetida no duplica
	assert_eq!(job.run_once(10).await.unwrap(), 0);
	let events = everything(stores).await;
	assert_eq!(events.len(), 1);
	assert_eq!(events[0].kind(), AuditEventKind::IpBlockExpired);
	assert_eq!(events[0].at(), ts(T0 + HOUR));
	assert_eq!(events[0].ip().unwrap().to_string(), IP);
	assert!(events[0].actor().is_none());
	// el segundo expira cuando le toca
	clock.set(ts(T0 + 100 + HOUR + 5));
	assert_eq!(job.run_once(10).await.unwrap(), 1);
	let events = everything(stores).await;
	assert_eq!(events.len(), 2);
	assert_eq!(events[0].at(), ts(T0 + 100 + HOUR));
	// los dos quedan cerrados como expirados
	let historical = stores
		.ip_blocks
		.search(&IpBlockFilter::default(), 1, ts(T0 + 100 + HOUR + 5))
		.await
		.unwrap()
		.blocks;
	assert!(historical.iter().all(|b| b.ended().is_some()));
}

// El lote limita cuántos se cierran por pasada
pub async fn the_expiry_pass_respects_its_batch_limit(stores: &Stores) {
	for n in 0..5_u64 {
		store_block(stores, n + 1, &format!("198.51.100.{}", n + 1), T0).await;
	}
	let clock = Arc::new(ManualClock::new(ts(T0 + HOUR + 10)));
	let job = expiry(stores, &clock);
	assert_eq!(job.run_once(2).await.unwrap(), 2);
	assert_eq!(job.run_once(2).await.unwrap(), 2);
	assert_eq!(job.run_once(2).await.unwrap(), 1);
	assert_eq!(job.run_once(2).await.unwrap(), 0);
	assert_eq!(everything(stores).await.len(), 5);
}

// «El primero que termina el bloqueo gana»: un desbloqueo del administrador
// y el cierre por expiración simultáneos dejan un solo evento de fin
pub async fn concurrent_unblock_and_expiry_leave_a_single_end_event(stores: &Stores) {
	store_block(stores, 1, IP, T0 - 120).await;
	// la hora aún no pasó para el desbloqueo: ambos ven el bloqueo vigente
	// o ambos vencido según el reloj; con el reloj en la expiración exacta el
	// desbloqueo ya no encuentra uno vigente y solo expira.
	let clock = Arc::new(ManualClock::new(ts(T0 - 120 + HOUR)));
	let job = Arc::new(expiry(stores, &clock));
	let unblock = Arc::new(UnblockIp::new(
		Arc::new(StaticTokenAdminAuthenticator::new(Some(TOKEN))),
		stores.uow.clone(),
		clock.clone(),
	));
	let bearer = format!("Bearer {TOKEN}");
	let (expired, unblocked) = tokio::join!(
		{
			let job = job.clone();
			tokio::spawn(async move { job.run_once(10).await })
		},
		{
			let unblock = unblock.clone();
			let bearer = bearer.clone();
			tokio::spawn(async move { unblock.handle(Some(&bearer), IP).await })
		}
	);
	expired.unwrap().unwrap();
	assert_eq!(unblocked.unwrap(), Err(AuditAdminError::NotFound));
	let ends: Vec<AuditEventKind> = kinds(stores)
		.await
		.into_iter()
		.filter(|k| {
			matches!(
				k,
				AuditEventKind::IpBlockExpired | AuditEventKind::IpUnblocked
			)
		})
		.collect();
	assert_eq!(ends, [AuditEventKind::IpBlockExpired]);
}
