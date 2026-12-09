//! Pruebas de contrato de los puertos de alertas y de detección. Reciben los
//! puertos del backend (`Stores`): el mismo cuerpo corre contra memoria y
//! contra PostgreSQL.

use std::sync::Arc;

use identity_provider::audit_and_security::application::ports::{
	AlertFilter, EventSelector, PAGE_SIZE,
};
use identity_provider::audit_and_security::application::{
	ApprovedTypes, CentralCopySubscriber, DetectionRules, EvaluateDetections, IngestOutcome,
};
use identity_provider::audit_and_security::domain::{
	AlertSubject, ClientId, ClientIp, DetectionType, DetectionWindow, EventType,
	OperationalFailureKind, OriginContext, Subject,
};
use identity_provider::audit_and_security::infrastructure::NoopAlertSink;
use identity_provider::audit_and_security::infrastructure::memory::ManualClock;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use serde_json::json;

use super::backends::Stores;
use super::support::{
	failure, ip_subject, operational_alert, reuse_alert, store, store_alerts, sub_n, sub_subject,
	threshold_alert, ts,
};

const DAY: i64 = 86_400;
const IP: &str = "203.0.113.7";

async fn all_alerts(stores: &Stores) -> Vec<identity_provider::audit_and_security::domain::Alert> {
	stores
		.alerts
		.search(&AlertFilter::default(), 1)
		.await
		.expect("consulta")
		.alerts
}

// FR-016, FR-017: cada forma de alerta vuelve idéntica (ventana, umbral,
// conteos observados, clase operativa e instante)
pub async fn alerts_round_trip_with_every_field_of_each_shape(stores: &Stores) {
	let originals = vec![
		threshold_alert(1, ip_subject(IP), 1_000),
		threshold_alert(2, sub_subject(&sub_n(7)), 2_000),
		reuse_alert(3, "app-fletes", 3_000),
		operational_alert(
			4,
			"k-2026-12",
			OperationalFailureKind::RotationFailure,
			4_000,
		),
		operational_alert(5, "k-2026-12", OperationalFailureKind::LimitDisable, 5_000),
	];
	store_alerts(&*stores.uow, &originals).await;
	let found = all_alerts(stores).await;
	assert_eq!(found.len(), originals.len());
	for original in &originals {
		assert!(found.contains(original), "{original:?}");
	}
	let threshold = found.iter().find(|a| a.id() == originals[0].id()).unwrap();
	let window = threshold.window().expect("ventana");
	assert_eq!(window.end(), ts(1_000));
	assert_eq!(window.start(), ts(1_000 - 900));
	let evidence = threshold.evidence().expect("evidencia");
	assert_eq!(
		(evidence.threshold_failures, evidence.threshold_distinct),
		(50, 20)
	);
	assert_eq!(
		(evidence.observed_failures, evidence.observed_distinct),
		(55, 21)
	);
}

// FR-014: la última alerta es por tipo Y sujeto
pub async fn the_latest_alert_is_per_type_and_subject(stores: &Stores) {
	store_alerts(
		&*stores.uow,
		&[
			threshold_alert(1, ip_subject(IP), 1_000),
			threshold_alert(2, ip_subject(IP), 5_000),
			threshold_alert(3, ip_subject(IP), 3_000),
			threshold_alert(4, ip_subject("203.0.113.8"), 9_000),
		],
	)
	.await;
	let mut tx = stores.uow.begin().await.unwrap();
	let latest = tx
		.alerts()
		.lock_latest_raised_at(DetectionType::IpManyAccounts, &ip_subject(IP))
		.await
		.unwrap();
	assert_eq!(latest, Some(ts(5_000)));
	// otro tipo con el mismo valor de sujeto no cuenta
	assert_eq!(
		tx.alerts()
			.lock_latest_raised_at(DetectionType::AccountManyIps, &ip_subject(IP))
			.await
			.unwrap(),
		None
	);
	// una IP sin alertas
	assert_eq!(
		tx.alerts()
			.lock_latest_raised_at(DetectionType::IpManyAccounts, &ip_subject("203.0.113.9"))
			.await
			.unwrap(),
		None
	);
	// lo que la propia transacción inserta también cuenta
	tx.alerts()
		.insert(&threshold_alert(5, ip_subject(IP), 7_000))
		.await
		.unwrap();
	assert_eq!(
		tx.alerts()
			.lock_latest_raised_at(DetectionType::IpManyAccounts, &ip_subject(IP))
			.await
			.unwrap(),
		Some(ts(7_000))
	);
	tx.commit().await.unwrap();
}

// ADR-004: soltar la transacción descarta las alertas
pub async fn a_dropped_transaction_discards_its_alerts(stores: &Stores) {
	{
		let mut tx = stores.uow.begin().await.unwrap();
		tx.alerts()
			.insert(&threshold_alert(1, ip_subject(IP), 1_000))
			.await
			.unwrap();
		// se suelta sin `commit`
	}
	assert!(all_alerts(stores).await.is_empty());
}

// FR-017: de más reciente a más antigua; a igual instante, la última creada
pub async fn alerts_are_ordered_newest_first_then_latest_created(stores: &Stores) {
	store_alerts(
		&*stores.uow,
		&[
			reuse_alert(1, "a", 1_000),
			reuse_alert(2, "b", 3_000),
			reuse_alert(3, "c", 3_000),
			reuse_alert(4, "d", 2_000),
		],
	)
	.await;
	let ids: Vec<String> = all_alerts(stores)
		.await
		.iter()
		.map(|a| a.subject().value())
		.collect();
	assert_eq!(ids, ["c", "b", "d", "a"]);
}

async fn seed_one_of_each(stores: &Stores) {
	store_alerts(
		&*stores.uow,
		&[
			threshold_alert(1, ip_subject(IP), 1_000),
			threshold_alert(2, sub_subject(&sub_n(7)), 2_000),
			reuse_alert(3, "app-fletes", 3_000),
			operational_alert(4, "k-1", OperationalFailureKind::RotationFailure, 4_000),
		],
	)
	.await;
}

async fn subjects_of(stores: &Stores, filter: &AlertFilter) -> Vec<String> {
	stores
		.alerts
		.search(filter, 1)
		.await
		.unwrap()
		.alerts
		.iter()
		.map(|a| a.subject().value())
		.collect()
}

// FR-017: cada filtro selecciona solo lo suyo
pub async fn each_alert_filter_selects_only_matching_alerts(stores: &Stores) {
	seed_one_of_each(stores).await;
	let by = |f: AlertFilter| async move { subjects_of(stores, &f).await };
	assert_eq!(
		by(AlertFilter {
			ip: Some(ClientIp::parse("::ffff:203.0.113.7").unwrap()),
			..AlertFilter::default()
		})
		.await,
		[IP]
	);
	assert_eq!(
		by(AlertFilter {
			subject: Some(Subject::parse(&sub_n(7)).unwrap()),
			..AlertFilter::default()
		})
		.await,
		[sub_n(7)]
	);
	assert_eq!(
		by(AlertFilter {
			client_id: Some(ClientId::parse("app-fletes").unwrap()),
			..AlertFilter::default()
		})
		.await,
		["app-fletes"]
	);
	for (kind, expected) in [
		(DetectionType::IpManyAccounts, IP.to_owned()),
		(DetectionType::AccountManyIps, sub_n(7)),
		(DetectionType::CredentialReuse, "app-fletes".to_owned()),
		(DetectionType::OperationalFailure, "k-1".to_owned()),
	] {
		assert_eq!(
			by(AlertFilter {
				detection: Some(kind),
				..AlertFilter::default()
			})
			.await,
			[expected]
		);
	}
	// un valor sin alertas no devuelve nada
	assert!(
		by(AlertFilter {
			client_id: Some(ClientId::parse("otro").unwrap()),
			..AlertFilter::default()
		})
		.await
		.is_empty()
	);
	// sin filtros, todas
	assert_eq!(by(AlertFilter::default()).await.len(), 4);
}

// FR-017: los filtros se combinan con Y y el rango incluye ambos extremos
pub async fn alert_filters_combine_and_the_range_is_inclusive(stores: &Stores) {
	seed_one_of_each(stores).await;
	let by = |f: AlertFilter| async move { subjects_of(stores, &f).await };
	// un sujeto no puede ser IP y `sub` a la vez: el Y deja vacío
	assert!(
		by(AlertFilter {
			ip: Some(ClientIp::parse(IP).unwrap()),
			subject: Some(Subject::parse(&sub_n(7)).unwrap()),
			..AlertFilter::default()
		})
		.await
		.is_empty()
	);
	// tipo y rango compatibles
	assert_eq!(
		by(AlertFilter {
			detection: Some(DetectionType::IpManyAccounts),
			from: Some(ts(1_000)),
			to: Some(ts(1_000)),
			..AlertFilter::default()
		})
		.await,
		[IP]
	);
	// extremos incluidos: 2_000 y 3_000
	assert_eq!(
		by(AlertFilter {
			from: Some(ts(2_000)),
			to: Some(ts(3_000)),
			..AlertFilter::default()
		})
		.await,
		["app-fletes".to_owned(), sub_n(7)]
	);
	// un instante fuera
	assert!(
		by(AlertFilter {
			from: Some(ts(4_001)),
			..AlertFilter::default()
		})
		.await
		.is_empty()
	);
	assert!(
		by(AlertFilter {
			to: Some(ts(999)),
			..AlertFilter::default()
		})
		.await
		.is_empty()
	);
	// una alerta de hace 400 días sigue ahí con sus valores originales
	store_alerts(
		&*stores.uow,
		&[threshold_alert(
			9,
			ip_subject("198.51.100.1"),
			10 - 400 * DAY,
		)],
	)
	.await;
	let old = stores
		.alerts
		.search(
			&AlertFilter {
				ip: Some(ClientIp::parse("198.51.100.1").unwrap()),
				..AlertFilter::default()
			},
			1,
		)
		.await
		.unwrap();
	assert_eq!(
		old.alerts,
		[threshold_alert(
			9,
			ip_subject("198.51.100.1"),
			10 - 400 * DAY
		)]
	);
}

// FR-017: páginas de 100
pub async fn alert_pages_hold_one_hundred_and_report_more(stores: &Stores) {
	let alerts: Vec<_> = (1..=101_u64)
		.map(|n| reuse_alert(n, "app", 1_000 + i64::try_from(n).unwrap()))
		.collect();
	store_alerts(&*stores.uow, &alerts).await;
	let first = stores
		.alerts
		.search(&AlertFilter::default(), 1)
		.await
		.unwrap();
	assert_eq!(first.alerts.len(), PAGE_SIZE);
	assert!(first.has_more);
	assert_eq!(first.alerts[0].raised_at(), ts(1_101));
	let second = stores
		.alerts
		.search(&AlertFilter::default(), 2)
		.await
		.unwrap();
	assert_eq!(second.alerts.len(), 1);
	assert!(!second.has_more);
	assert_eq!(second.alerts[0].raised_at(), ts(1_001));
	let third = stores
		.alerts
		.search(&AlertFilter::default(), 3)
		.await
		.unwrap();
	assert!(third.alerts.is_empty() && !third.has_more);
}

fn selector() -> EventSelector {
	EventSelector {
		origin: OriginContext::Authentication,
		types: vec![EventType::parse("login_failed").unwrap()],
	}
}

fn window(end: i64) -> DetectionWindow {
	DetectionWindow::ending_at(ts(end), 900)
}

// FR-009, FR-010, FR-011: solo cuentan fallos con `sub` e IP conocidos,
// dentro de la ventana (extremos incluidos); distintos por cuenta o por IP
pub async fn window_counts_use_known_account_and_ip_inside_the_window(stores: &Stores) {
	let ip = ClientIp::parse(IP).unwrap();
	let events = vec![
		// 4 fallos desde IP contra 3 cuentas
		failure(1, Some(&sub_n(1)), Some(IP), 5_000),
		failure(2, Some(&sub_n(1)), Some(IP), 5_100),
		failure(3, Some(&sub_n(2)), Some(IP), 5_200),
		failure(4, Some(&sub_n(3)), Some(IP), 5_500),
		// extremos de la ventana [4_600, 5_500]: 4_600 dentro, 4_599 fuera
		failure(5, Some(&sub_n(4)), Some(IP), 4_600),
		failure(6, Some(&sub_n(5)), Some(IP), 4_599),
		// fuera por arriba
		failure(7, Some(&sub_n(6)), Some(IP), 5_501),
		// sin `sub` o sin IP: no cuentan
		failure(8, None, Some(IP), 5_000),
		failure(9, Some(&sub_n(8)), None, 5_000),
		// otra IP
		failure(10, Some(&sub_n(9)), Some("203.0.113.8"), 5_000),
	];
	store(&*stores.uow, &events).await;
	let mut tx = stores.uow.begin().await.unwrap();
	let from_ip = tx
		.detection_window()
		.failures_from_ip(&selector(), &ip, &window(5_500))
		.await
		.unwrap();
	assert_eq!((from_ip.failures, from_ip.distinct), (5, 4));
	// contra la cuenta 1: 2 fallos desde 1 IP
	let sub = Subject::parse(&sub_n(1)).unwrap();
	let against = tx
		.detection_window()
		.failures_against_account(&selector(), &sub, &window(5_500))
		.await
		.unwrap();
	assert_eq!((against.failures, against.distinct), (2, 1));
}

// la lectura de la ventana ve lo escrito en la propia transacción (el
// evento recién ingerido) y no lo de otra sin confirmar
pub async fn window_counts_see_the_events_of_their_own_transaction(stores: &Stores) {
	let ip = ClientIp::parse(IP).unwrap();
	store(
		&*stores.uow,
		&[failure(1, Some(&sub_n(1)), Some(IP), 5_000)],
	)
	.await;
	let mut tx = stores.uow.begin().await.unwrap();
	tx.central_events()
		.insert_if_absent(&failure(2, Some(&sub_n(2)), Some(IP), 5_000))
		.await
		.unwrap();
	let count = tx
		.detection_window()
		.failures_from_ip(&selector(), &ip, &window(5_000))
		.await
		.unwrap();
	assert_eq!((count.failures, count.distinct), (2, 2));
	// soltar la transacción descarta el pendiente
	drop(tx);
	let mut tx = stores.uow.begin().await.unwrap();
	let count = tx
		.detection_window()
		.failures_from_ip(&selector(), &ip, &window(5_000))
		.await
		.unwrap();
	assert_eq!((count.failures, count.distinct), (1, 1));
}

// la selección es por contexto Y tipo; sin tipos no cuenta nada
pub async fn window_counts_ignore_other_origins_and_unselected_types(stores: &Stores) {
	use identity_provider::audit_and_security::domain::{CentralEvent, NewCentralEvent};
	let ip = ClientIp::parse(IP).unwrap();
	let other = |n: u64, origin: OriginContext, kind: &str| {
		CentralEvent::register(
			NewCentralEvent {
				source_event_id: super::support::event_id(n),
				origin,
				event_type: EventType::parse(kind).unwrap(),
				subject: Some(Subject::parse(&sub_n(1)).unwrap()),
				client_id: None,
				ip: Some(ip),
				occurred_at: ts(5_000),
				payload: json!({}),
			},
			ts(5_000),
		)
	};
	store(
		&*stores.uow,
		&[
			failure(1, Some(&sub_n(1)), Some(IP), 5_000),
			other(2, OriginContext::Authorization, "login_failed"),
			other(3, OriginContext::Authentication, "password_changed"),
		],
	)
	.await;
	let mut tx = stores.uow.begin().await.unwrap();
	let count = tx
		.detection_window()
		.failures_from_ip(&selector(), &ip, &window(5_000))
		.await
		.unwrap();
	assert_eq!((count.failures, count.distinct), (1, 1));
	let nothing = EventSelector {
		origin: OriginContext::Authentication,
		types: Vec::new(),
	};
	let count = tx
		.detection_window()
		.failures_from_ip(&nothing, &ip, &window(5_000))
		.await
		.unwrap();
	assert_eq!((count.failures, count.distinct), (0, 0));
}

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
) -> Arc<CentralCopySubscriber> {
	Arc::new(
		CentralCopySubscriber::new(
			origin,
			ApprovedTypes::documented(origin).with_extra(rules().types_for(origin)),
			stores.uow.clone(),
			clock.clone(),
		)
		.with_detection(
			Arc::new(EvaluateDetections::new(rules())),
			Arc::new(NoopAlertSink),
		),
	)
}

fn login_failed(sub: u32, occurred_at: i64) -> OutboxMessage {
	OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "login_failed".to_owned(),
			aggregate_type: "login".to_owned(),
			aggregate_id: "x".to_owned(),
			payload: json!({"sub": sub_n(sub), "ip": IP}),
			occurred_at: ts(occurred_at),
		},
	)
}

// US-003 (detección), US-005: de extremo a extremo por el suscriptor sobre
// el backend real: crea, deduplica y no repite ante una redelivery
pub async fn detection_through_the_subscriber_creates_deduplicates_and_is_idempotent(
	stores: &Stores,
) {
	let clock = Arc::new(ManualClock::new(ts(1_800_000_000)));
	let auth = subscriber(stores, &clock, OriginContext::Authentication);
	let keys = subscriber(stores, &clock, OriginContext::KeyManagement);
	let now = 1_800_000_000;
	for n in 0..49_u32 {
		auth.ingest(&login_failed(n % 20, now)).await.unwrap();
	}
	assert!(all_alerts(stores).await.is_empty());
	let triggering = login_failed(0, now);
	assert_eq!(auth.ingest(&triggering).await, Ok(IngestOutcome::Stored));
	let alerts = all_alerts(stores).await;
	assert_eq!(alerts.len(), 1);
	assert_eq!(alerts[0].detection(), DetectionType::IpManyAccounts);
	assert_eq!(
		alerts[0].subject(),
		&AlertSubject::Ip(ClientIp::parse(IP).unwrap())
	);
	// la misma entrega otra vez y un fallo más: sin alertas nuevas
	assert_eq!(auth.ingest(&triggering).await, Ok(IngestOutcome::Duplicate));
	auth.ingest(&login_failed(1, now)).await.unwrap();
	assert_eq!(all_alerts(stores).await.len(), 1);
	// un fallo operativo: una alerta, y el mismo evento otra vez no
	let rotation = OutboxMessage::from_new(
		2,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "rotation_failed".to_owned(),
			aggregate_type: "key".to_owned(),
			aggregate_id: "k".to_owned(),
			payload: json!({"kid": "k-2026-12"}),
			occurred_at: ts(now),
		},
	);
	keys.ingest(&rotation).await.unwrap();
	keys.ingest(&rotation).await.unwrap();
	let alerts = all_alerts(stores).await;
	assert_eq!(alerts.len(), 2);
	assert_eq!(alerts[0].detection(), DetectionType::OperationalFailure);
	assert_eq!(
		alerts[0].operational_kind(),
		Some(OperationalFailureKind::RotationFailure)
	);
}

// FR-014 bajo concurrencia: ocho ingestas simultáneas que cumplen la
// detección para la misma IP crean una sola alerta
pub async fn concurrent_evaluations_of_one_subject_create_a_single_alert(stores: &Stores) {
	let now = 1_800_000_000;
	let clock = Arc::new(ManualClock::new(ts(now)));
	// 60 fallos ya confirmados contra 25 cuentas: cualquier ingesta cumple
	let seed: Vec<_> = (0..60_u32)
		.map(|n| failure(u64::from(n) + 1, Some(&sub_n(n % 25)), Some(IP), now))
		.collect();
	store(&*stores.uow, &seed).await;
	let auth = subscriber(stores, &clock, OriginContext::Authentication);
	let mut tasks = tokio::task::JoinSet::new();
	for n in 0..8_u32 {
		let auth = Arc::clone(&auth);
		tasks.spawn(async move { auth.ingest(&login_failed(n, now)).await });
	}
	while let Some(result) = tasks.join_next().await {
		assert_eq!(result.unwrap(), Ok(IngestOutcome::Stored));
	}
	let alerts = all_alerts(stores).await;
	assert_eq!(alerts.len(), 1, "{alerts:?}");
}
