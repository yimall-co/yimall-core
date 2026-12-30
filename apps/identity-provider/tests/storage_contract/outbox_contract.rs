//! Contrato del *outbox* de `client-registry` (ADR-004): el mismo cuerpo contra
//! el adaptador en memoria y contra PostgreSQL.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use identity_provider::client_registry::application::ports::{Transaction, UnitOfWork};
use identity_provider::client_registry::domain::{AuditEvent, Client};
use identity_provider::outbox::{
	EventId, NewOutboxMessage, OutboxMessage, OutboxRelay, OutboxStore, OutboxSubscriber,
	SubscriberError, SubscriberRegistry,
};
use identity_provider::shared_kernel::Timestamp;
use serde_json::json;

use super::support::{CLIENT_A, simple_client, ts};

pub const TYPE: &str = "client_suspended";

pub fn message(event_type: &str, aggregate: &str, n: i64) -> NewOutboxMessage {
	NewOutboxMessage {
		schema_version: 1,
		event_type: event_type.to_owned(),
		aggregate_type: "client".to_owned(),
		aggregate_id: aggregate.to_owned(),
		payload: json!({"n": n, "client_id": aggregate}),
		occurred_at: ts(1_800_000_000 + n),
	}
}

/// Inserta los eventos en una transacción y la confirma.
pub async fn enqueue_all(uow: &dyn UnitOfWork, items: &[(&str, &str, i64)]) -> Vec<EventId> {
	let mut tx = uow.begin().await.expect("transacción");
	let mut ids = Vec::new();
	for (event_type, aggregate, n) in items {
		ids.push(
			tx.outbox()
				.enqueue(message(event_type, aggregate, *n))
				.await
				.expect("encolar"),
		);
	}
	tx.commit().await.expect("confirmar");
	ids
}

fn types() -> Vec<String> {
	vec![TYPE.to_owned()]
}

pub async fn an_enqueued_event_is_stored_with_its_fields_and_a_unique_id(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let ids = enqueue_all(uow, &[(TYPE, "a", 1), (TYPE, "a", 2)]).await;
	assert_ne!(ids[0], ids[1]);
	let pending = outbox.pending().await.expect("pendientes");
	assert_eq!(pending.len(), 2);
	let first = &pending[0].message;
	assert_eq!(first.event_id, ids[0]);
	assert_eq!(first.schema_version, 1);
	assert_eq!(first.event_type, TYPE);
	assert_eq!(first.aggregate_type, "client");
	assert_eq!(first.aggregate_id, "a");
	assert_eq!(first.payload, json!({"n": 1, "client_id": "a"}));
	assert_eq!(first.occurred_at, ts(1_800_000_001));
	assert!(first.seq < pending[1].message.seq, "orden de inserción");
	assert!(pending[0].resolved.is_empty());
}

pub async fn a_dropped_transaction_leaves_no_event_and_no_client(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let client = simple_client(CLIENT_A, 1_800_000_000);
	{
		let mut tx = uow.begin().await.expect("transacción");
		tx.clients().insert(&client).await.expect("insertar");
		tx.outbox()
			.enqueue(message(TYPE, "a", 1))
			.await
			.expect("encolar");
		// se suelta sin confirmar
	}
	assert!(outbox.pending().await.unwrap().is_empty());
	let tx = uow.begin().await.expect("transacción");
	assert!(clients_get(tx, &client).await.is_none());
}

async fn clients_get(mut tx: Box<dyn Transaction + '_>, client: &Client) -> Option<Client> {
	tx.clients().get(client.id()).await.expect("leer")
}

pub async fn a_commit_stores_client_audit_and_event_together(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let mut client = simple_client(CLIENT_A, 1_800_000_000);
	let mut tx = uow.begin().await.expect("transacción");
	tx.clients().insert(&client).await.expect("insertar");
	for event in client.pull_events() {
		tx.audit()
			.append(AuditEvent::from(&event))
			.await
			.expect("auditar");
	}
	tx.outbox()
		.enqueue(message(TYPE, client.id().as_str(), 1))
		.await
		.expect("encolar");
	tx.commit().await.expect("confirmar");
	assert_eq!(outbox.pending().await.unwrap().len(), 1);
	let mut tx = uow.begin().await.expect("transacción");
	assert!(tx.clients().get(client.id()).await.unwrap().is_some());
}

pub async fn only_the_head_of_each_aggregate_is_claimed(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	enqueue_all(
		uow,
		&[
			(TYPE, "a", 1),
			(TYPE, "b", 1),
			(TYPE, "a", 2),
			(TYPE, "b", 2),
		],
	)
	.await;
	let batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	let heads: Vec<(String, i64)> = batch
		.messages()
		.iter()
		.map(|p| {
			(
				p.message.aggregate_id.clone(),
				p.message.payload["n"].as_i64().unwrap(),
			)
		})
		.collect();
	assert_eq!(heads, [("a".to_owned(), 1), ("b".to_owned(), 1)]);
	// el límite recorta por orden de inserción
	batch.rollback().await.unwrap();
	let limited = outbox.begin_batch(&types(), &[], 1).await.unwrap();
	assert_eq!(limited.messages().len(), 1);
	assert_eq!(limited.messages()[0].message.aggregate_id, "a");
}

// SKIP LOCKED: lo reclamado por un lote no se entrega a otro, ni tampoco los
// posteriores de su agregado
pub async fn a_claimed_head_is_not_given_to_another_batch(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	enqueue_all(uow, &[(TYPE, "a", 1), (TYPE, "a", 2), (TYPE, "b", 1)]).await;
	let first = outbox.begin_batch(&types(), &[], 1).await.unwrap();
	assert_eq!(first.messages()[0].message.aggregate_id, "a");
	let second = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	let seen: Vec<(String, i64)> = second
		.messages()
		.iter()
		.map(|p| {
			(
				p.message.aggregate_id.clone(),
				p.message.payload["n"].as_i64().unwrap(),
			)
		})
		.collect();
	assert_eq!(seen, [("b".to_owned(), 1)], "ni a#1 (reclamada) ni a#2");
}

pub async fn types_and_exclusions_filter_the_heads_without_unblocking_the_aggregate(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let ids = enqueue_all(
		uow,
		&[
			("other", "a", 1),
			(TYPE, "a", 2),
			(TYPE, "b", 1),
			(TYPE, "b", 2),
		],
	)
	.await;
	// un tipo sin suscriptores no bloquea: a#2 es la cabeza de a
	let batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	let heads: Vec<i64> = batch
		.messages()
		.iter()
		.map(|p| p.message.payload["n"].as_i64().unwrap())
		.collect();
	assert_eq!(heads, [2, 1]);
	batch.rollback().await.unwrap();
	// la cabeza excluida (en espera de reintento) sigue bloqueando a su agregado
	let excluded = outbox
		.begin_batch(&types(), std::slice::from_ref(&ids[2]), 10)
		.await
		.unwrap();
	let heads: Vec<(String, i64)> = excluded
		.messages()
		.iter()
		.map(|p| {
			(
				p.message.aggregate_id.clone(),
				p.message.payload["n"].as_i64().unwrap(),
			)
		})
		.collect();
	assert_eq!(heads, [("a".to_owned(), 2)]);
	excluded.rollback().await.unwrap();
	// sin tipos no hay lote
	let none = outbox.begin_batch(&[], &[], 10).await.unwrap();
	assert!(none.messages().is_empty());
}

pub async fn confirm_set_aside_and_remove_apply_on_commit(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let ids = enqueue_all(uow, &[(TYPE, "a", 1), (TYPE, "b", 1)]).await;
	let at = ts(1_800_000_100);
	let mut batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	batch.confirm(&ids[0], "audit", at).await.unwrap();
	batch.confirm(&ids[0], "audit", at).await.unwrap(); // idempotente
	batch
		.set_aside(&ids[0], "mail", "malformado", at)
		.await
		.unwrap();
	batch
		.set_aside(&ids[0], "mail", "malformado", at)
		.await
		.unwrap(); // idempotente
	batch.remove(&ids[1]).await.unwrap();
	batch.commit().await.unwrap();

	let pending = outbox.pending().await.unwrap();
	assert_eq!(pending.len(), 1);
	assert_eq!(pending[0].message.event_id, ids[0]);
	let mut resolved = pending[0].resolved.clone();
	resolved.sort();
	assert_eq!(resolved, ["audit", "mail"]);
	let failed = outbox.failed().await.unwrap();
	assert_eq!(failed.len(), 1);
	assert_eq!(failed[0].event_id, ids[0]);
	assert_eq!(failed[0].subscriber, "mail");
	assert_eq!(failed[0].reason, "malformado");
	assert_eq!(failed[0].failed_at, at);
	assert_eq!(failed[0].payload, json!({"n": 1, "client_id": "a"}));
	assert_eq!(failed[0].event_type, TYPE);

	// eliminar la fila conserva el evento fallido
	let mut batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	batch.remove(&ids[0]).await.unwrap();
	batch.commit().await.unwrap();
	assert!(outbox.pending().await.unwrap().is_empty());
	assert_eq!(outbox.failed().await.unwrap().len(), 1);
}

pub async fn a_rolled_back_batch_discards_its_writes(
	uow: &dyn UnitOfWork,
	outbox: &dyn OutboxStore,
) {
	let ids = enqueue_all(uow, &[(TYPE, "a", 1)]).await;
	{
		let mut batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
		batch.confirm(&ids[0], "audit", ts(1)).await.unwrap();
		batch.set_aside(&ids[0], "mail", "x", ts(1)).await.unwrap();
		batch.remove(&ids[0]).await.unwrap();
		batch.rollback().await.unwrap();
	}
	let pending = outbox.pending().await.unwrap();
	assert_eq!(pending.len(), 1);
	assert!(pending[0].resolved.is_empty());
	assert!(outbox.failed().await.unwrap().is_empty());
	// y el bloqueo se liberó
	let batch = outbox.begin_batch(&types(), &[], 10).await.unwrap();
	assert_eq!(batch.messages().len(), 1);
}

/// Suscriptor que registra las entregas y rechaza de forma permanente la
/// de `poison`.
struct Recorder {
	seen: Mutex<Vec<(String, i64)>>,
	poison: i64,
}

#[async_trait]
impl OutboxSubscriber for Recorder {
	fn name(&self) -> &str {
		"recorder"
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		let n = message.payload["n"].as_i64().unwrap_or_default();
		if n == self.poison && message.aggregate_id == "a" {
			return Err(SubscriberError::Permanent("no procesable".to_owned()));
		}
		self.seen
			.lock()
			.unwrap()
			.push((message.aggregate_id.clone(), n));
		Ok(())
	}
}

// ADR-004 de extremo a extremo con el almacén real: orden por agregado,
// apartado del envenenado sin bloquear, filas eliminadas al confirmar
pub async fn the_relay_delivers_in_aggregate_order_and_sets_poisoned_events_aside(
	uow: &dyn UnitOfWork,
	store: Arc<dyn OutboxStore>,
) {
	enqueue_all(
		uow,
		&[
			(TYPE, "a", 1),
			(TYPE, "a", 2),
			(TYPE, "b", 1),
			(TYPE, "a", 3),
			(TYPE, "b", 2),
		],
	)
	.await;
	let recorder = Arc::new(Recorder {
		seen: Mutex::new(Vec::new()),
		poison: 2,
	});
	let relay = OutboxRelay::new(
		store.clone(),
		SubscriberRegistry::new().subscribe(TYPE, recorder.clone()),
		Arc::new(|| Timestamp::from_epoch_secs(1_800_000_500)),
	);
	for _ in 0..6 {
		relay.poll_once().await.expect("sondeo");
	}
	let seen = recorder.seen.lock().unwrap().clone();
	let order = |aggregate: &str| -> Vec<i64> {
		seen.iter()
			.filter(|(a, _)| a == aggregate)
			.map(|(_, n)| *n)
			.collect()
	};
	assert_eq!(order("a"), [1, 3], "a#2 apartado, a#3 continúa");
	assert_eq!(order("b"), [1, 2]);
	assert!(store.pending().await.unwrap().is_empty());
	let failed = store.failed().await.unwrap();
	assert_eq!(failed.len(), 1);
	assert_eq!(failed[0].payload["n"], 2);
	assert_eq!(
		failed[0].failed_at,
		Timestamp::from_epoch_secs(1_800_000_500)
	);
	let unique: HashSet<_> = seen.iter().collect();
	assert_eq!(unique.len(), seen.len(), "sin duplicados");
}
