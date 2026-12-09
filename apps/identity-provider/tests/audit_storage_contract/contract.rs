//! Pruebas de contrato de los puertos de almacenamiento de
//! `audit-and-security`. Solo conocen `&dyn UnitOfWork` y
//! `&dyn CentralEventQueries`: el mismo cuerpo corre contra memoria y contra
//! PostgreSQL.

use std::time::Duration;

use identity_provider::audit_and_security::application::ports::{
	CentralEventQueries, EventFilter, PAGE_SIZE, UnitOfWork,
};
use identity_provider::audit_and_security::domain::{
	ClientId, EventType, OriginContext, RETENTION_SECS, Subject,
};

use super::support::{SUB_A, SUB_B, event, event_id, first_page, full_event, store, ts};

const DAY: i64 = 86_400;

// FR-001: todos los campos del origen, el contexto y `stored_at` vuelven
// idénticos (incluida la carga JSON anidada)
pub async fn an_event_round_trips_with_every_field(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let original = full_event(
		1,
		OriginContext::Authentication,
		"login_failed",
		SUB_A,
		"app-fletes",
		1_000,
	);
	store(uow, std::slice::from_ref(&original)).await;
	let found = first_page(queries).await;
	assert_eq!(found, vec![original]);
}

// los opcionales ausentes vuelven ausentes (key-management no tiene sub/IP)
pub async fn optional_fields_round_trip_as_absent(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let original = event(1, OriginContext::KeyManagement, "key_revoked", 1_000, 1_001);
	store(uow, std::slice::from_ref(&original)).await;
	let found = first_page(queries).await;
	assert_eq!(found, vec![original]);
	assert!(found[0].subject().is_none());
	assert!(found[0].client_id().is_none() && found[0].ip().is_none());
}

// FR-002 / FR-004: un duplicado no se guarda y no modifica el original
pub async fn a_duplicate_source_event_is_stored_once_and_not_modified(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let first = event(1, OriginContext::KeyManagement, "key_revoked", 1_000, 1_001);
	store(uow, std::slice::from_ref(&first)).await;

	let other = full_event(
		1,
		OriginContext::Authentication,
		"login_failed",
		SUB_A,
		"otro",
		9_999,
	);
	let mut tx = uow.begin().await.unwrap();
	assert!(!tx.central_events().insert_if_absent(&other).await.unwrap());
	// el rechazo de un duplicado no aborta la transacción
	let second = event(
		2,
		OriginContext::KeyManagement,
		"rotation_failed",
		2_000,
		2_001,
	);
	assert!(tx.central_events().insert_if_absent(&second).await.unwrap());
	tx.commit().await.unwrap();

	let found = first_page(queries).await;
	assert_eq!(found.len(), 2);
	assert!(found.contains(&first), "el original no se modifica");
	assert!(found.contains(&second));
}

// FR-002: dentro de una misma transacción también
pub async fn a_duplicate_within_one_transaction_is_ignored(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let one = event(1, OriginContext::KeyManagement, "key_revoked", 1_000, 1_001);
	let mut tx = uow.begin().await.unwrap();
	assert!(tx.central_events().insert_if_absent(&one).await.unwrap());
	assert!(!tx.central_events().insert_if_absent(&one).await.unwrap());
	tx.commit().await.unwrap();
	assert_eq!(first_page(queries).await.len(), 1);
}

// ADR-004: la copia y el registro de idempotencia se confirman o se
// descartan juntos
pub async fn dropping_a_transaction_discards_event_and_idempotency_record(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let one = event(1, OriginContext::KeyManagement, "key_revoked", 1_000, 1_001);
	{
		let mut tx = uow.begin().await.unwrap();
		assert!(
			tx.processed_events()
				.mark("sub-1", one.source_event_id(), ts(5))
				.await
				.unwrap()
		);
		assert!(tx.central_events().insert_if_absent(&one).await.unwrap());
		// se suelta sin `commit`
	}
	assert!(first_page(queries).await.is_empty());
	// ni la copia ni la marca quedaron: el reintento guarda
	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.processed_events()
			.mark("sub-1", one.source_event_id(), ts(6))
			.await
			.unwrap()
	);
	assert!(tx.central_events().insert_if_absent(&one).await.unwrap());
	tx.commit().await.unwrap();
	assert_eq!(first_page(queries).await.len(), 1);
}

// la marca de idempotencia es por (suscriptor, evento) y persiste
pub async fn the_idempotency_mark_is_per_subscriber_and_event_and_persists(
	uow: &dyn UnitOfWork,
	_queries: &dyn CentralEventQueries,
) {
	let id = event_id(1);
	let mut tx = uow.begin().await.unwrap();
	assert!(tx.processed_events().mark("a", &id, ts(1)).await.unwrap());
	assert!(!tx.processed_events().mark("a", &id, ts(2)).await.unwrap());
	assert!(tx.processed_events().mark("b", &id, ts(3)).await.unwrap());
	assert!(
		tx.processed_events()
			.mark("a", &event_id(2), ts(4))
			.await
			.unwrap()
	);
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(!tx.processed_events().mark("a", &id, ts(9)).await.unwrap());
	assert!(!tx.processed_events().mark("b", &id, ts(9)).await.unwrap());
	assert!(tx.processed_events().mark("c", &id, ts(9)).await.unwrap());
	tx.commit().await.unwrap();
}

// FR-006: de más reciente a más antiguo; a igual instante, el último guardado
// primero
pub async fn search_orders_newest_first_then_latest_inserted(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	store(
		uow,
		&[
			event(1, OriginContext::KeyManagement, "key_revoked", 300, 300),
			event(2, OriginContext::KeyManagement, "key_revoked", 100, 100),
			event(3, OriginContext::KeyManagement, "key_revoked", 300, 300),
			event(4, OriginContext::KeyManagement, "key_revoked", 200, 200),
		],
	)
	.await;
	let ids: Vec<String> = first_page(queries)
		.await
		.iter()
		.map(|e| e.source_event_id().as_str().to_owned())
		.collect();
	let expected: Vec<String> = [3, 1, 4, 2]
		.map(|n| event_id(n).as_str().to_owned())
		.to_vec();
	assert_eq!(ids, expected);
}

/// Cinco eventos que se distinguen por cada filtro.
async fn mixed_events(uow: &dyn UnitOfWork) {
	store(
		uow,
		&[
			full_event(
				1,
				OriginContext::Authentication,
				"login_failed",
				SUB_A,
				"app-fletes",
				1_000,
			),
			full_event(
				2,
				OriginContext::Authorization,
				"code_reuse",
				SUB_A,
				"app-fletes",
				2_000,
			),
			full_event(
				3,
				OriginContext::Authorization,
				"code_reuse",
				SUB_B,
				"app-tienda",
				3_000,
			),
			event(4, OriginContext::KeyManagement, "key_revoked", 4_000, 4_001),
			full_event(
				5,
				OriginContext::Authentication,
				"login_failed",
				SUB_B,
				"app-tienda",
				5_000,
			),
		],
	)
	.await;
}

async fn ids_for(queries: &dyn CentralEventQueries, filter: EventFilter) -> Vec<u64> {
	queries
		.search(&filter, 1)
		.await
		.unwrap()
		.events
		.iter()
		.map(|e| u64::from_str_radix(&e.source_event_id().as_str()[24..], 16).unwrap())
		.collect()
}

// FR-006: cada filtro se puede usar solo
pub async fn each_filter_selects_only_matching_events(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	mixed_events(uow).await;
	let by = |f: EventFilter| ids_for(queries, f);
	assert_eq!(by(EventFilter::default()).await, [5, 4, 3, 2, 1]);
	assert_eq!(
		by(EventFilter {
			origin: Some(OriginContext::Authorization),
			..Default::default()
		})
		.await,
		[3, 2]
	);
	assert_eq!(
		by(EventFilter {
			origin: Some(OriginContext::KeyManagement),
			..Default::default()
		})
		.await,
		[4]
	);
	assert_eq!(
		by(EventFilter {
			origin: Some(OriginContext::ClientRegistry),
			..Default::default()
		})
		.await,
		Vec::<u64>::new()
	);
	assert_eq!(
		by(EventFilter {
			subject: Some(Subject::parse(SUB_A).unwrap()),
			..Default::default()
		})
		.await,
		[2, 1]
	);
	assert_eq!(
		by(EventFilter {
			client_id: Some(ClientId::parse("app-tienda").unwrap()),
			..Default::default()
		})
		.await,
		[5, 3]
	);
	assert_eq!(
		by(EventFilter {
			event_type: Some(EventType::parse("code_reuse").unwrap()),
			..Default::default()
		})
		.await,
		[3, 2]
	);
	// el filtro por sub no devuelve eventos sin sub
	assert!(
		!by(EventFilter {
			subject: Some(Subject::parse(SUB_A).unwrap()),
			..Default::default()
		})
		.await
		.contains(&4)
	);
}

// FR-006: los filtros combinados exigen todos; el rango incluye ambos extremos
pub async fn combined_filters_require_all_and_the_range_is_inclusive(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	mixed_events(uow).await;
	let sub_a = Subject::parse(SUB_A).unwrap();
	assert_eq!(
		ids_for(
			queries,
			EventFilter {
				origin: Some(OriginContext::Authorization),
				subject: Some(sub_a.clone()),
				from: Some(ts(1_500)),
				to: Some(ts(3_500)),
				..Default::default()
			}
		)
		.await,
		[2]
	);
	// ambos extremos incluidos
	assert_eq!(
		ids_for(
			queries,
			EventFilter {
				from: Some(ts(2_000)),
				to: Some(ts(4_000)),
				..Default::default()
			}
		)
		.await,
		[4, 3, 2]
	);
	assert_eq!(
		ids_for(
			queries,
			EventFilter {
				from: Some(ts(5_001)),
				..Default::default()
			}
		)
		.await,
		Vec::<u64>::new()
	);
	assert_eq!(
		ids_for(
			queries,
			EventFilter {
				to: Some(ts(999)),
				..Default::default()
			}
		)
		.await,
		Vec::<u64>::new()
	);
	// rango invertido: vacío
	assert_eq!(
		ids_for(
			queries,
			EventFilter {
				from: Some(ts(4_000)),
				to: Some(ts(2_000)),
				..Default::default()
			}
		)
		.await,
		Vec::<u64>::new()
	);
}

// FR-006: páginas de 100 (150 eventos: 100 y 50)
pub async fn pages_hold_one_hundred_events_and_report_more(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	assert_eq!(PAGE_SIZE, 100);
	let events: Vec<_> = (1..=150_u64)
		.map(|n| {
			event(
				n,
				OriginContext::KeyManagement,
				"key_revoked",
				i64::try_from(n).unwrap() * 10,
				0,
			)
		})
		.collect();
	store(uow, &events).await;

	let filter = EventFilter::default();
	let page1 = queries.search(&filter, 1).await.unwrap();
	assert_eq!(page1.events.len(), 100);
	assert!(page1.has_more);
	let page2 = queries.search(&filter, 2).await.unwrap();
	assert_eq!(page2.events.len(), 50);
	assert!(!page2.has_more);
	let page3 = queries.search(&filter, 3).await.unwrap();
	assert!(page3.events.is_empty() && !page3.has_more);

	// sin solapes y en orden descendente continuo
	let instants: Vec<i64> = page1
		.events
		.iter()
		.chain(&page2.events)
		.map(|e| e.occurred_at().epoch_secs())
		.collect();
	let mut sorted = instants.clone();
	sorted.sort_unstable_by(|a, b| b.cmp(a));
	sorted.dedup();
	assert_eq!(instants, sorted);
	assert_eq!(instants.len(), 150);
}

// exactamente 100 eventos: una página, sin más
pub async fn exactly_one_page_has_no_more(uow: &dyn UnitOfWork, queries: &dyn CentralEventQueries) {
	let events: Vec<_> = (1..=100_u64)
		.map(|n| {
			event(
				n,
				OriginContext::KeyManagement,
				"key_revoked",
				i64::try_from(n).unwrap(),
				0,
			)
		})
		.collect();
	store(uow, &events).await;
	let page = queries.search(&EventFilter::default(), 1).await.unwrap();
	assert_eq!(page.events.len(), 100);
	assert!(!page.has_more);
}

// FR-005 / BR-028 / NFR-006: 89 días siguen; 90 ya no
pub async fn retention_removes_events_stored_90_days_ago_and_keeps_89(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	let now = 1_800_000_000;
	store(
		uow,
		&[
			event(
				1,
				OriginContext::KeyManagement,
				"key_revoked",
				now - 200 * DAY,
				now - 90 * DAY,
			),
			event(
				2,
				OriginContext::KeyManagement,
				"key_revoked",
				now - 200 * DAY,
				now - 89 * DAY,
			),
			event(
				3,
				OriginContext::KeyManagement,
				"key_revoked",
				now - 200 * DAY,
				now - 120 * DAY,
			),
			event(
				4,
				OriginContext::KeyManagement,
				"key_revoked",
				now - 200 * DAY,
				now - 90 * DAY + 1,
			),
			// los 90 días cuentan desde `stored_at`, no desde `occurred_at`
			event(
				5,
				OriginContext::KeyManagement,
				"key_revoked",
				now - 400 * DAY,
				now,
			),
		],
	)
	.await;

	let mut tx = uow.begin().await.unwrap();
	let purged = tx
		.central_events()
		.purge_stored_at_or_before(ts(now - RETENTION_SECS))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(purged, 2);

	let mut left = ids_for(queries, EventFilter::default()).await;
	left.sort_unstable();
	assert_eq!(left, [2, 4, 5]);

	// una segunda ejecución no elimina nada más
	let mut tx = uow.begin().await.unwrap();
	let again = tx
		.central_events()
		.purge_stored_at_or_before(ts(now - RETENTION_SECS))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(again, 0);
}

// una purga descartada (sin commit) no elimina nada
pub async fn a_dropped_purge_removes_nothing(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	store(
		uow,
		&[event(1, OriginContext::KeyManagement, "key_revoked", 1, 1)],
	)
	.await;
	{
		let mut tx = uow.begin().await.unwrap();
		assert_eq!(
			tx.central_events()
				.purge_stored_at_or_before(ts(100))
				.await
				.unwrap(),
			1
		);
	}
	assert_eq!(first_page(queries).await.len(), 1);
}

// FR-002: dos inserciones concurrentes del mismo evento dejan exactamente uno
pub async fn two_concurrent_inserts_of_one_source_event_leave_one(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	async fn attempt(uow: &dyn UnitOfWork, stored_at: i64) -> bool {
		let event = event(
			1,
			OriginContext::KeyManagement,
			"key_revoked",
			10,
			stored_at,
		);
		let mut tx = uow.begin().await.unwrap();
		let inserted = tx.central_events().insert_if_absent(&event).await.unwrap();
		let marked = tx
			.processed_events()
			.mark("s", event.source_event_id(), ts(1))
			.await
			.unwrap();
		assert_eq!(inserted, marked, "copia y marca coinciden");
		// mantiene la transacción abierta para que se solapen
		tokio::time::sleep(Duration::from_millis(150)).await;
		tx.commit().await.unwrap();
		inserted
	}
	let (a, b) = tokio::join!(attempt(uow, 11), attempt(uow, 12));
	assert_eq!(
		[a, b].iter().filter(|inserted| **inserted).count(),
		1,
		"{a} {b}"
	);
	assert_eq!(first_page(queries).await.len(), 1);
}

// ADR-002: las consultas no esperan a los escritores abiertos ni ven lo no
// confirmado
pub async fn queries_do_not_wait_for_open_writers(
	uow: &dyn UnitOfWork,
	queries: &dyn CentralEventQueries,
) {
	store(
		uow,
		&[event(1, OriginContext::KeyManagement, "key_revoked", 1, 1)],
	)
	.await;
	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.central_events()
			.insert_if_absent(&event(2, OriginContext::KeyManagement, "key_revoked", 2, 2))
			.await
			.unwrap()
	);
	let found = tokio::time::timeout(
		Duration::from_secs(5),
		queries.search(&EventFilter::default(), 1),
	)
	.await
	.expect("la consulta no debe esperar al escritor")
	.unwrap();
	assert_eq!(found.events.len(), 1);
}
