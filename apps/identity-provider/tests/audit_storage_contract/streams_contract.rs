//! Pruebas de contrato de los puertos de streams SSF (T-04). Reciben los
//! puertos del backend (`Stores`): el mismo cuerpo corre contra memoria y
//! contra PostgreSQL.

use std::sync::Arc;
use std::time::Duration;

use identity_provider::audit_and_security::application::ports::{AuditActor, StreamAuditKind};
use identity_provider::audit_and_security::application::{
	ClientLifecycleSubscriber, ClientLifecycleTypes, LifecycleOutcome,
};
use identity_provider::audit_and_security::domain::{
	ClientId, Delivery, DeliveryEndpoint, DeliveryMethod, RequestedEvents, Stream, StreamStatus,
};
use identity_provider::audit_and_security::infrastructure::SystemClock;
use identity_provider::audit_and_security::infrastructure::memory::RecordingAuditTrail;
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use serde_json::json;

use super::backends::Stores;
use super::support::ts;

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).expect("client_id")
}

fn push_stream(client_id: &str, at: i64) -> Stream {
	Stream::create(
		client(client_id),
		Delivery::new(
			DeliveryMethod::Push,
			Some(DeliveryEndpoint::parse("https://fletes.co/ssf?t=1").expect("endpoint")),
		)
		.expect("entrega"),
		RequestedEvents::parse(["session-revoked", "https://ejemplo.co/otro"]).expect("eventos"),
		ts(at),
	)
}

fn poll_stream(client_id: &str, at: i64) -> Stream {
	Stream::create(
		client(client_id),
		Delivery::new(DeliveryMethod::Poll, None).expect("entrega"),
		RequestedEvents::parse(["account-enabled"]).expect("eventos"),
		ts(at),
	)
}

async fn insert(stores: &Stores, stream: &Stream) -> bool {
	let mut tx = stores.uow.begin().await.expect("tx");
	let inserted = tx
		.streams()
		.insert_if_absent(stream)
		.await
		.expect("insertar");
	tx.commit().await.expect("commit");
	inserted
}

async fn find(stores: &Stores, client_id: &str) -> Option<Stream> {
	stores
		.streams
		.find(&client(client_id))
		.await
		.expect("consulta")
}

/// Cambia el stream bajo candado y confirma.
async fn change(stores: &Stores, client_id: &str, apply: impl FnOnce(&mut Stream)) {
	let mut tx = stores.uow.begin().await.expect("tx");
	let mut stream = tx
		.streams()
		.lock_by_client(&client(client_id))
		.await
		.expect("candado")
		.expect("existe");
	apply(&mut stream);
	tx.streams().save(&stream).await.expect("guardar");
	tx.commit().await.expect("commit");
}

// FR-038, FR-041: cada forma de stream vuelve idéntica (entrega, eventos
// pedidos, estado, marca del administrador y estado previo a la suspensión)
pub async fn streams_round_trip_with_every_field(stores: &Stores) {
	let push = push_stream("app-fletes", 1_000);
	let poll = poll_stream("app-rutas", 2_000);
	let mut suspended = push_stream("app-suspendida", 3_000);
	suspended.suspend(ts(3_100));
	let mut disabled = poll_stream("app-deshabilitada", 4_000);
	disabled.disable_by_administrator(ts(4_100));
	let mut disabled_in_suspension = push_stream("app-ambas", 5_000);
	disabled_in_suspension.suspend(ts(5_100));
	disabled_in_suspension.disable_by_administrator(ts(5_200));
	let all = [push, poll, suspended, disabled, disabled_in_suspension];
	for stream in &all {
		assert!(insert(stores, stream).await);
	}
	for stream in &all {
		let found = find(stores, stream.client_id().as_str())
			.await
			.expect("existe");
		assert_eq!(&found, stream, "{:?}", stream.client_id());
	}
	let push = find(stores, "app-fletes").await.unwrap();
	assert_eq!(push.requested().as_slice().len(), 2);
	assert_eq!(push.delivered_events().len(), 1);
	assert_eq!(push.created_at(), ts(1_000));
	assert!(find(stores, "app-desconocida").await.is_none());
}

// FR-039, BR-012: el segundo stream del mismo cliente no se inserta ni
// modifica el primero
pub async fn a_second_stream_for_one_client_is_not_inserted(stores: &Stores) {
	let first = push_stream("app-fletes", 1_000);
	assert!(insert(stores, &first).await);
	assert!(!insert(stores, &poll_stream("app-fletes", 2_000)).await);
	assert_eq!(find(stores, "app-fletes").await.unwrap(), first);
	// dentro de una misma transacción también
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.streams()
			.insert_if_absent(&poll_stream("app-rutas", 3_000))
			.await
			.unwrap()
	);
	assert!(
		!tx.streams()
			.insert_if_absent(&poll_stream("app-rutas", 3_001))
			.await
			.unwrap()
	);
	tx.commit().await.unwrap();
	assert_eq!(
		find(stores, "app-rutas").await.unwrap().created_at(),
		ts(3_000)
	);
}

// FR-041, FR-044: lo guardado bajo candado persiste (configuración y estado)
pub async fn saved_changes_persist_configuration_and_status(stores: &Stores) {
	insert(stores, &push_stream("app-fletes", 1_000)).await;
	change(stores, "app-fletes", |stream| {
		stream.reconfigure(
			Delivery::new(DeliveryMethod::Poll, None).unwrap(),
			RequestedEvents::parse(["account-disabled", "account-purged"]).unwrap(),
			ts(1_100),
		);
		stream
			.request_status(StreamStatus::Paused, ts(1_200))
			.unwrap();
	})
	.await;
	let found = find(stores, "app-fletes").await.unwrap();
	assert_eq!(found.delivery().method(), DeliveryMethod::Poll);
	assert!(found.delivery().endpoint().is_none());
	assert_eq!(found.requested().as_slice().len(), 2);
	assert_eq!(found.status(), StreamStatus::Paused);
	assert_eq!(found.updated_at(), ts(1_200));
	assert_eq!(found.created_at(), ts(1_000));
}

// ADR-004: soltar la transacción descarta inserciones, cambios y borrados
pub async fn a_dropped_transaction_discards_stream_changes(stores: &Stores) {
	insert(stores, &push_stream("app-fletes", 1_000)).await;
	{
		let mut tx = stores.uow.begin().await.unwrap();
		assert!(
			tx.streams()
				.insert_if_absent(&poll_stream("app-rutas", 2_000))
				.await
				.unwrap()
		);
		let mut stream = tx
			.streams()
			.lock_by_client(&client("app-fletes"))
			.await
			.unwrap()
			.unwrap();
		stream.disable_by_administrator(ts(2_100));
		tx.streams().save(&stream).await.unwrap();
		// lo escrito se ve dentro de la propia transacción
		assert!(tx.streams().delete(&client("app-fletes")).await.unwrap());
		assert!(
			tx.streams()
				.lock_by_client(&client("app-fletes"))
				.await
				.unwrap()
				.is_none()
		);
	}
	assert!(find(stores, "app-rutas").await.is_none());
	assert_eq!(
		find(stores, "app-fletes").await.unwrap().status(),
		StreamStatus::Enabled
	);
}

// FR-042: eliminar devuelve si existía; descartar sus SETs sin ninguno no falla
pub async fn deleting_removes_the_stream_and_reports_whether_it_existed(stores: &Stores) {
	insert(stores, &push_stream("app-fletes", 1_000)).await;
	insert(stores, &poll_stream("app-rutas", 1_000)).await;
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.streams().delete(&client("app-fletes")).await.unwrap());
	assert!(!tx.streams().delete(&client("app-fletes")).await.unwrap());
	assert_eq!(
		tx.pending_sets()
			.discard_for_client(&client("app-fletes"))
			.await
			.unwrap(),
		0,
		"sin SETs pendientes del cliente"
	);
	tx.commit().await.unwrap();
	assert!(find(stores, "app-fletes").await.is_none());
	assert!(
		find(stores, "app-rutas").await.is_some(),
		"otro cliente intacto"
	);
	// un candado sobre un cliente sin stream no devuelve nada
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.streams()
			.lock_by_client(&client("app-fletes"))
			.await
			.unwrap()
			.is_none()
	);
}

// guardar un stream que no existe es un error de almacenamiento, no un alta
pub async fn saving_an_unknown_stream_fails(stores: &Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.streams()
			.save(&push_stream("app-fantasma", 1_000))
			.await
			.is_err()
	);
}

// FR-039: varias altas simultáneas del mismo cliente dejan un solo stream
pub async fn concurrent_creates_leave_a_single_stream(stores: &Stores) {
	let mut tasks = Vec::new();
	for n in 0..8_i64 {
		let uow = Arc::clone(&stores.uow);
		tasks.push(tokio::spawn(async move {
			let mut tx = uow.begin().await.expect("tx");
			let inserted = tx
				.streams()
				.insert_if_absent(&poll_stream("app-fletes", 1_000 + n))
				.await
				.expect("insertar");
			tx.commit().await.expect("commit");
			inserted
		}));
	}
	let mut inserted = 0;
	for task in tasks {
		if task.await.expect("tarea") {
			inserted += 1;
		}
	}
	assert_eq!(inserted, 1);
	assert!(find(stores, "app-fletes").await.is_some());
}

// FR-044, FR-071: quien bloquea el stream espera a la transacción abierta y
// luego ve su resultado (sin pérdida de actualizaciones)
pub async fn locking_waits_for_the_open_transaction_and_sees_its_result(stores: &Stores) {
	insert(stores, &push_stream("app-fletes", 1_000)).await;
	let mut tx = stores.uow.begin().await.unwrap();
	let mut stream = tx
		.streams()
		.lock_by_client(&client("app-fletes"))
		.await
		.unwrap()
		.unwrap();
	let uow = Arc::clone(&stores.uow);
	let waiter = tokio::spawn(async move {
		let mut tx = uow.begin().await.expect("tx");
		let seen = tx
			.streams()
			.lock_by_client(&client("app-fletes"))
			.await
			.expect("candado")
			.expect("existe")
			.status();
		tx.commit().await.expect("commit");
		seen
	});
	tokio::time::sleep(Duration::from_millis(300)).await;
	assert!(!waiter.is_finished(), "el segundo candado debía esperar");
	stream.disable_by_administrator(ts(2_000));
	tx.streams().save(&stream).await.unwrap();
	tx.commit().await.unwrap();
	let seen = tokio::time::timeout(Duration::from_secs(10), waiter)
		.await
		.expect("termina")
		.expect("tarea");
	assert_eq!(seen, StreamStatus::Disabled);
}

// US-021: el suscriptor de ciclo de vida sobre el almacenamiento real
// (suspensión, estado previo persistido, reactivación, revocación)
pub async fn the_lifecycle_subscriber_applies_notices_on_stored_streams(stores: &Stores) {
	let audit = Arc::new(RecordingAuditTrail::new());
	let subscriber = ClientLifecycleSubscriber::new(
		ClientLifecycleTypes::new(
			["test.suspended"],
			["test.reactivated"],
			["test.revoked"],
			[],
		),
		Arc::clone(&stores.uow),
		audit.clone(),
		Arc::new(SystemClock),
	);
	let notice = |event_type: &str, client: &str| {
		OutboxMessage::from_new(
			1,
			EventId::generate().expect("id"),
			NewOutboxMessage {
				schema_version: 1,
				event_type: event_type.to_owned(),
				aggregate_type: "client".to_owned(),
				aggregate_id: client.to_owned(),
				payload: json!({"client_id": client}),
				occurred_at: ts(1_000),
			},
		)
	};
	for previous in [
		StreamStatus::Enabled,
		StreamStatus::Paused,
		StreamStatus::Disabled,
	] {
		let id = format!("app-{}", previous.as_str());
		insert(stores, &push_stream(&id, 1_000)).await;
		change(stores, &id, |stream| {
			stream.request_status(previous, ts(1_100)).unwrap();
		})
		.await;
		let suspend = notice("test.suspended", &id);
		assert_eq!(
			subscriber.apply(&suspend).await,
			Ok(LifecycleOutcome::Applied)
		);
		let paused = find(stores, &id).await.unwrap();
		assert_eq!(paused.status(), StreamStatus::Paused);
		assert_eq!(paused.suspended_from(), Some(previous));
		// FR-067: el mismo aviso otra vez no cambia nada
		assert_eq!(
			subscriber.apply(&suspend).await,
			Ok(LifecycleOutcome::Unchanged)
		);
		assert_eq!(
			subscriber.apply(&notice("test.reactivated", &id)).await,
			Ok(LifecycleOutcome::Applied)
		);
		let restored = find(stores, &id).await.unwrap();
		assert_eq!(restored.status(), previous, "{previous:?}");
		assert_eq!(restored.suspended_from(), None);
	}
	insert(stores, &poll_stream("app-revocada", 1_000)).await;
	assert_eq!(
		subscriber
			.apply(&notice("test.revoked", "app-revocada"))
			.await,
		Ok(LifecycleOutcome::Applied)
	);
	assert!(find(stores, "app-revocada").await.is_none());
	let kinds: Vec<StreamAuditKind> = audit.events().iter().map(|e| e.kind).collect();
	assert_eq!(
		kinds
			.iter()
			.filter(|k| **k == StreamAuditKind::Paused)
			.count(),
		// tres suspensiones y la reactivación que devuelve `paused`
		4
	);
	for (kind, expected) in [
		(StreamAuditKind::Resumed, 1),
		(StreamAuditKind::Disabled, 1),
	] {
		assert_eq!(kinds.iter().filter(|k| **k == kind).count(), expected);
	}
	assert_eq!(kinds.last(), Some(&StreamAuditKind::Deleted));
	assert!(
		audit
			.events()
			.iter()
			.all(|e| e.actor == AuditActor::Context("client-registry"))
	);
}
