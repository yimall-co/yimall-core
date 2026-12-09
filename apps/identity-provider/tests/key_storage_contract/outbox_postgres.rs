//! Pruebas del *outbox* que solo tienen sentido contra PostgreSQL real
//! (ADR-004, ADR-002): atomicidad con el cambio, restricciones, aislamiento
//! de esquema y dos instancias del relay compitiendo. Se omiten sin
//! `TEST_DATABASE_URL`.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use identity_provider::key_management::domain::Algorithm;
use identity_provider::outbox::{
	NewOutboxMessage, OutboxMessage, OutboxRelay, OutboxStore, OutboxSubscriber, SubscriberError,
	SubscriberRegistry,
};
use identity_provider::shared_kernel::Timestamp;

use super::backends::{PgBackend, sqlstate};
use super::outbox_contract::{TYPE, enqueue_all, message};
use super::support::{active, ts};

macro_rules! pg_tests {
	($($name:ident => |$backend:ident| $body:block),+ $(,)?) => {
		$(
			#[tokio::test(flavor = "multi_thread")]
			async fn $name() {
				let Some($backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
					return;
				};
				$body
			}
		)+
	};
}

/// Suscriptor compartido por dos relays: registra el orden real de entrega.
struct Shared {
	seen: Mutex<Vec<(String, i64)>>,
}

#[async_trait]
impl OutboxSubscriber for Shared {
	fn name(&self) -> &str {
		"shared"
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		tokio::task::yield_now().await;
		self.seen.lock().unwrap().push((
			message.aggregate_id.clone(),
			message.payload["n"].as_i64().unwrap(),
		));
		Ok(())
	}
}

pg_tests! {
	// BR-016 / ADR-004: si falla el evento, no queda el cambio del agregado
	// (ni su evento): una sola transacción
	a_failing_event_rolls_back_the_aggregate_change => |backend| {
		let key = active(Algorithm::Es256, 3, 1_800_000_000);
		let mut tx = backend.uow().begin().await.unwrap();
		tx.keys().insert(&key).await.unwrap();
		let invalid = NewOutboxMessage {
			schema_version: 0, // viola outbox_schema_version_positive
			..message(TYPE, key.kid().as_str(), 1)
		};
		assert!(tx.outbox().enqueue(invalid).await.is_err());
		assert!(tx.commit().await.is_err(), "la transacción abortó");
		assert_eq!(backend.count("SELECT count(*) FROM keys").await, 0);
		assert_eq!(backend.count("SELECT count(*) FROM outbox").await, 0);
	},

	// BR-016: y viceversa, si falla el cambio no queda el evento
	a_failing_aggregate_change_leaves_no_event => |backend| {
		let key = active(Algorithm::Es256, 4, 1_800_000_000);
		{
			let mut tx = backend.uow().begin().await.unwrap();
			tx.keys().insert(&key).await.unwrap();
			tx.outbox().enqueue(message(TYPE, key.kid().as_str(), 1)).await.unwrap();
			// un kid repetido en la misma transacción es un conflicto
			assert!(tx.keys().insert(&key).await.is_err());
			// no se confirma
		}
		assert_eq!(backend.count("SELECT count(*) FROM keys").await, 0);
		assert_eq!(backend.count("SELECT count(*) FROM outbox").await, 0);
	},

	// ADR-004 / ADR-002: sin FOREIGN KEY hacia otros esquemas; la única clave
	// foránea es interna (confirmaciones -> outbox)
	the_outbox_declares_no_foreign_key_to_another_schema => |backend| {
		let cross = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c \
				 JOIN pg_class t ON t.oid = c.conrelid \
				 JOIN pg_namespace tn ON tn.oid = t.relnamespace \
				 JOIN pg_class r ON r.oid = c.confrelid \
				 JOIN pg_namespace rn ON rn.oid = r.relnamespace \
				 WHERE c.contype = 'f' AND tn.nspname = '{0}' AND rn.nspname <> '{0}'",
				backend.schema
			))
			.await;
		assert_eq!(cross, 0);
		let internal = backend
			.count(&format!(
				"SELECT count(*) FROM pg_constraint c \
				 JOIN pg_class t ON t.oid = c.conrelid \
				 JOIN pg_namespace tn ON tn.oid = t.relnamespace \
				 WHERE c.contype = 'f' AND tn.nspname = '{}' AND t.relname LIKE 'outbox%'",
				backend.schema
			))
			.await;
		assert_eq!(internal, 1);
	},

	// El identificador del evento es único y tiene formato UUID
	the_event_id_is_unique_and_well_formed => |backend| {
		let id = "00000000-0000-4000-8000-000000000001";
		let insert = format!(
			"INSERT INTO outbox (event_id, schema_version, event_type, aggregate_type, \
			 aggregate_id, payload, occurred_at) VALUES ('{id}', 1, 't', 'key', 'a', '{{}}', now())"
		);
		backend.exec(&insert).await.unwrap();
		let duplicate = backend.exec(&insert).await.unwrap_err();
		assert_eq!(sqlstate(&duplicate), "23505");
		let malformed = backend
			.exec(&insert.replace(id, "no-es-un-uuid"))
			.await
			.unwrap_err();
		assert_eq!(sqlstate(&malformed), "23514");
	},

	// Eliminar la fila elimina sus confirmaciones; los eventos fallidos se
	// conservan
	removing_a_row_removes_its_confirmations_but_keeps_failed_events => |backend| {
		let ids = enqueue_all(backend.uow(), &[(TYPE, "a", 1)]).await;
		let types = vec![TYPE.to_owned()];
		let mut batch = backend.outbox().begin_batch(&types, &[], 10).await.unwrap();
		batch.confirm(&ids[0], "one", ts(5)).await.unwrap();
		batch.set_aside(&ids[0], "two", "motivo", ts(5)).await.unwrap();
		batch.commit().await.unwrap();
		assert_eq!(backend.count("SELECT count(*) FROM outbox_confirmations").await, 2);
		let mut batch = backend.outbox().begin_batch(&types, &[], 10).await.unwrap();
		batch.remove(&ids[0]).await.unwrap();
		batch.commit().await.unwrap();
		assert_eq!(backend.count("SELECT count(*) FROM outbox_confirmations").await, 0);
		assert_eq!(backend.count("SELECT count(*) FROM outbox_failed_events").await, 1);
	},

	// Un evento confirmado sobrevive a un reinicio: otra «instancia» del
	// almacén lo ve pendiente y lo entrega (US-015, FR-042)
	a_committed_event_survives_a_restart_and_is_delivered_later => |backend| {
		enqueue_all(backend.uow(), &[(TYPE, "a", 1)]).await;
		let restarted: Arc<dyn OutboxStore> = Arc::new(backend.another_outbox());
		let sub = Arc::new(Shared { seen: Mutex::new(Vec::new()) });
		let relay = OutboxRelay::new(
			restarted.clone(),
			SubscriberRegistry::new().subscribe(TYPE, sub.clone()),
			Arc::new(|| Timestamp::from_epoch_secs(10)),
		);
		relay.poll_once().await.unwrap();
		assert_eq!(sub.seen.lock().unwrap().len(), 1);
		assert!(restarted.pending().await.unwrap().is_empty());
	},

	// Dos instancias del relay sobre la misma base: sin pérdida, sin entrega
	// concurrente duplicada y con orden por agregado
	two_relay_instances_deliver_everything_once_and_in_aggregate_order => |backend| {
		let mut items = Vec::new();
		let aggregates = ["a", "b", "c", "d", "e", "f"];
		for n in 1..=6 {
			for aggregate in aggregates {
				items.push((TYPE, aggregate, n));
			}
		}
		enqueue_all(backend.uow(), &items).await;
		let sub = Arc::new(Shared { seen: Mutex::new(Vec::new()) });
		let make = || {
			let store: Arc<dyn OutboxStore> = Arc::new(backend.another_outbox());
			Arc::new(OutboxRelay::new(
				store,
				SubscriberRegistry::new().subscribe(TYPE, sub.clone()),
				Arc::new(|| Timestamp::from_epoch_secs(10)),
			))
		};
		let (one, two) = (make(), make());
		let drain = |relay: Arc<OutboxRelay>| async move {
			for _ in 0..40 {
				relay.poll_once().await.unwrap();
			}
		};
		tokio::join!(drain(one), drain(two));
		let seen = sub.seen.lock().unwrap().clone();
		assert_eq!(seen.len(), 36, "sin pérdidas ni duplicados: {seen:?}");
		for aggregate in aggregates {
			let order: Vec<i64> = seen
				.iter()
				.filter(|(a, _)| a == aggregate)
				.map(|(_, n)| *n)
				.collect();
			assert_eq!(order, [1, 2, 3, 4, 5, 6], "orden de {aggregate}");
		}
		assert_eq!(backend.count("SELECT count(*) FROM outbox").await, 0);
		assert_eq!(backend.count("SELECT count(*) FROM outbox_confirmations").await, 0);
	},
}
