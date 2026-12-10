//! Pruebas de contrato de los SETs pendientes, los `client_id` por cuenta y
//! la lectura por correlación (T-05). El mismo cuerpo corre contra memoria y
//! contra PostgreSQL.

use std::sync::Arc;

use identity_provider::audit_and_security::application::ports::{SetSignError, SetSigner};
use identity_provider::audit_and_security::application::{
	ApprovedTypes, CentralCopySubscriber, GenerateSignals, SetSigning, SignalRules,
};
use identity_provider::audit_and_security::domain::{
	CentralEvent, ClientId, Delivery, DeliveryEndpoint, DeliveryMethod, EventType, Jti,
	NewCentralEvent, OriginContext, PendingSet, RequestedEvents, SET_DELIVERY_LEASE_SECS,
	SecurityEventToken, SetDiscardReason, SetEnvelope, SetState, SignalType, Stream, StreamStatus,
	Subject,
};
use identity_provider::audit_and_security::infrastructure::StaticClientMembership;
use identity_provider::audit_and_security::infrastructure::client_auth::StaticClientEligibility;
use identity_provider::audit_and_security::infrastructure::memory::{
	ManualClock, RecordingAuditTrail,
};
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxMessage};
use identity_provider::shared_kernel::Timestamp;
use serde_json::json;

use super::backends::Stores;
use super::support::{SUB_A, SUB_B, event_id, ts};

const T0: i64 = 1_800_000_000;

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).expect("client_id")
}

fn sub(raw: &str) -> Subject {
	Subject::parse(raw).expect("sub")
}

/// SET de `session-revoked` para `client_id`, generado en `at`.
fn set(jti: &str, client_id: &str, at: i64) -> PendingSet {
	let token = SecurityEventToken::signal(
		SetEnvelope {
			issuer: "https://idp.yimall.co",
			jti: Jti::parse(jti).expect("jti"),
			audience: client(client_id),
			issued_at: ts(at),
		},
		SignalType::SessionRevoked,
		&sub(SUB_A),
		ts(at),
		&[],
	)
	.expect("SET");
	PendingSet::issue(&token, ts(at))
}

async fn insert(stores: &Stores, sets: &[PendingSet]) {
	let mut tx = stores.uow.begin().await.expect("tx");
	for set in sets {
		tx.pending_sets().insert(set).await.expect("insertar SET");
	}
	tx.commit().await.expect("commit");
}

async fn get(stores: &Stores, jti: &str) -> Option<PendingSet> {
	stores
		.pending_sets
		.find(&Jti::parse(jti).expect("jti"))
		.await
		.expect("consulta")
}

// FR-049, FR-068: guarda jti, destinatario, claims, estado y marcas
pub async fn a_pending_set_round_trips_with_every_field(stores: &Stores) {
	let original = set("jti-1", "app-fletes", T0);
	insert(stores, std::slice::from_ref(&original)).await;
	let read = get(stores, "jti-1").await.expect("existe");
	assert_eq!(read, original);
	assert_eq!(read.state(), SetState::Pending);
	assert_eq!(read.client_id().as_str(), "app-fletes");
	assert_eq!(read.generated_at(), ts(T0));
	assert!(read.jws().is_none());
	assert_eq!(read.sign_attempts(), 0);
	assert!(read.claims().contains("\"jti\":\"jti-1\""));
	assert!(get(stores, "otro").await.is_none());
}

// El jti es único
pub async fn a_duplicate_jti_is_rejected(stores: &Stores) {
	insert(stores, &[set("jti-1", "app-a", T0)]).await;
	let mut tx = stores.uow.begin().await.expect("tx");
	assert!(
		tx.pending_sets()
			.insert(&set("jti-1", "app-b", T0))
			.await
			.is_err()
	);
	drop(tx);
	assert_eq!(
		get(stores, "jti-1").await.unwrap().client_id().as_str(),
		"app-a"
	);
}

// ADR-004: soltar la transacción descarta los SETs
pub async fn a_dropped_transaction_discards_its_sets(stores: &Stores) {
	let mut tx = stores.uow.begin().await.expect("tx");
	tx.pending_sets()
		.insert(&set("jti-1", "app-a", T0))
		.await
		.expect("insertar");
	drop(tx);
	assert!(get(stores, "jti-1").await.is_none());
}

// BR-025: firma, reintento, descarte y entrega persisten
pub async fn saved_outcomes_persist_signature_retries_and_resolution(stores: &Stores) {
	insert(
		stores,
		&[
			set("sign", "app-a", T0),
			set("retry", "app-a", T0),
			set("discard", "app-a", T0),
			set("deliver", "app-a", T0),
		],
	)
	.await;

	let mut signed = get(stores, "sign").await.unwrap();
	signed.attach_signature("a.b.c".to_owned()).unwrap();
	stores.pending_sets.save(&signed).await.unwrap();
	let read = get(stores, "sign").await.unwrap();
	assert_eq!(read.jws(), Some("a.b.c"));
	assert_eq!(read.state(), SetState::Pending);

	let mut retried = get(stores, "retry").await.unwrap();
	retried.record_sign_failure(ts(T0 + 10)).unwrap();
	retried.record_sign_failure(ts(T0 + 11)).unwrap();
	stores.pending_sets.save(&retried).await.unwrap();
	let read = get(stores, "retry").await.unwrap();
	assert_eq!(read.sign_attempts(), 2);
	assert_eq!(read.next_sign_attempt_at(), ts(T0 + 11 + 2));

	let mut discarded = get(stores, "discard").await.unwrap();
	discarded
		.discard(SetDiscardReason::EmissionExhausted, ts(T0 + 99))
		.unwrap();
	stores.pending_sets.save(&discarded).await.unwrap();
	let read = get(stores, "discard").await.unwrap();
	assert_eq!(read.state(), SetState::Discarded);
	assert_eq!(
		read.discard_reason(),
		Some(SetDiscardReason::EmissionExhausted)
	);
	assert_eq!(read.resolved_at(), Some(ts(T0 + 99)));

	let mut delivered = get(stores, "deliver").await.unwrap();
	delivered.attach_signature("x.y.z".to_owned()).unwrap();
	delivered.mark_delivered(ts(T0 + 5)).unwrap();
	stores.pending_sets.save(&delivered).await.unwrap();
	let read = get(stores, "deliver").await.unwrap();
	assert_eq!(read.state(), SetState::Delivered);
	assert_eq!(read.resolved_at(), Some(ts(T0 + 5)));

	// guardar un SET desconocido falla
	assert!(
		stores
			.pending_sets
			.save(&set("no-existe", "app-a", T0))
			.await
			.is_err()
	);
}

// BR-025: la toma arrienda; no entrega firmados, resueltos ni futuros
pub async fn claiming_leases_each_unsigned_set_to_one_runner(stores: &Stores) {
	insert(
		stores,
		&[
			set("old", "app-a", T0),
			set("new", "app-a", T0 + 5),
			set("signed", "app-a", T0),
		],
	)
	.await;
	let mut signed = get(stores, "signed").await.unwrap();
	signed.attach_signature("a.b.c".to_owned()).unwrap();
	stores.pending_sets.save(&signed).await.unwrap();

	let now = ts(T0 + 1);
	let first = stores
		.pending_sets
		.claim_unsigned_due(now, 10)
		.await
		.unwrap();
	let ids: Vec<&str> = first.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["old"], "ni el firmado ni el que aún no es debido");
	assert!(
		stores
			.pending_sets
			.claim_unsigned_due(now, 10)
			.await
			.unwrap()
			.is_empty(),
		"arrendado"
	);
	// vencido el arrendamiento (30 s) otro ejecutor lo retoma
	let later = stores
		.pending_sets
		.claim_unsigned_due(ts(T0 + 31), 10)
		.await
		.unwrap();
	let ids: Vec<&str> = later.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["old", "new"]);
	// el límite se respeta
	let one = stores
		.pending_sets
		.claim_unsigned_due(ts(T0 + 100), 1)
		.await
		.unwrap();
	assert_eq!(one.len(), 1);
}

// T-06: lo entregable es lo firmado y pendiente, del más antiguo, por cliente
pub async fn deliverable_sets_are_signed_pending_and_oldest_first(stores: &Stores) {
	insert(
		stores,
		&[
			set("b", "app-a", T0 + 2),
			set("a", "app-a", T0 + 1),
			set("unsigned", "app-a", T0),
			set("other", "app-b", T0),
			set("done", "app-a", T0),
		],
	)
	.await;
	for jti in ["a", "b", "other", "done"] {
		let mut s = get(stores, jti).await.unwrap();
		s.attach_signature(format!("{jti}.x.y")).unwrap();
		if jti == "done" {
			s.mark_delivered(ts(T0 + 9)).unwrap();
		}
		stores.pending_sets.save(&s).await.unwrap();
	}
	let sets = stores
		.pending_sets
		.deliverable_for_client(&client("app-a"), 10)
		.await
		.unwrap();
	let ids: Vec<&str> = sets.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["a", "b"]);
	let limited = stores
		.pending_sets
		.deliverable_for_client(&client("app-a"), 1)
		.await
		.unwrap();
	assert_eq!(limited.len(), 1);
}

// FR-042: eliminar el stream borra los SETs del cliente (y solo los suyos);
// cuenta los pendientes de entrega, también los de esta transacción
pub async fn removing_a_stream_clients_sets_deletes_them_and_counts_the_pending(stores: &Stores) {
	insert(
		stores,
		&[
			set("p1", "app-a", T0),
			set("p2", "app-a", T0),
			set("d1", "app-a", T0),
			set("keep", "app-b", T0),
		],
	)
	.await;
	let mut done = get(stores, "d1").await.unwrap();
	done.discard(SetDiscardReason::PushWindowElapsed, ts(T0 + 1))
		.unwrap();
	stores.pending_sets.save(&done).await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	tx.pending_sets()
		.insert(&set("p3", "app-a", T0))
		.await
		.unwrap();
	let count = tx
		.pending_sets()
		.discard_for_client(&client("app-a"))
		.await
		.unwrap();
	assert_eq!(
		count, 3,
		"p1, p2 y el de esta transacción; no el descartado"
	);
	tx.commit().await.unwrap();
	for jti in ["p1", "p2", "d1", "p3"] {
		assert!(get(stores, jti).await.is_none(), "{jti}");
	}
	assert!(get(stores, "keep").await.is_some());
	// sin dejar nada, un segundo descarte cuenta 0
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.pending_sets()
			.discard_for_client(&client("app-a"))
			.await
			.unwrap(),
		0
	);
}

// FR-080: se acumulan sin duplicar, por cuenta, y se olvidan
pub async fn account_clients_accumulate_without_duplicates_and_are_forgotten(stores: &Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	tx.account_clients()
		.remember(&sub(SUB_A), &[client("app-a"), client("app-b")], ts(T0))
		.await
		.unwrap();
	tx.account_clients()
		.remember(&sub(SUB_A), &[client("app-b"), client("app-c")], ts(T0 + 1))
		.await
		.unwrap();
	tx.account_clients()
		.remember(&sub(SUB_B), &[client("app-z")], ts(T0))
		.await
		.unwrap();
	assert_eq!(
		tx.account_clients().recall(&sub(SUB_A)).await.unwrap(),
		[client("app-a"), client("app-b"), client("app-c")],
		"ve lo de su propia transacción"
	);
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.account_clients()
			.recall(&sub(SUB_A))
			.await
			.unwrap()
			.len(),
		3
	);
	tx.account_clients().forget(&sub(SUB_A)).await.unwrap();
	assert!(
		tx.account_clients()
			.recall(&sub(SUB_A))
			.await
			.unwrap()
			.is_empty()
	);
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.account_clients()
			.recall(&sub(SUB_A))
			.await
			.unwrap()
			.is_empty()
	);
	assert_eq!(
		tx.account_clients().recall(&sub(SUB_B)).await.unwrap(),
		[client("app-z")],
		"otra cuenta intacta"
	);
}

pub async fn a_dropped_transaction_discards_account_clients(stores: &Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	tx.account_clients()
		.remember(&sub(SUB_A), &[client("app-a")], ts(T0))
		.await
		.unwrap();
	drop(tx);
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.account_clients()
			.recall(&sub(SUB_A))
			.await
			.unwrap()
			.is_empty()
	);
}

fn correlated(n: u64, origin: OriginContext, kind: &str, correlation: &str) -> CentralEvent {
	CentralEvent::register(
		NewCentralEvent {
			source_event_id: event_id(n),
			origin,
			event_type: EventType::parse(kind).expect("tipo"),
			subject: Some(sub(SUB_A)),
			client_id: Some(client("app-a")),
			ip: None,
			occurred_at: ts(T0),
			payload: json!({"correlation_id": correlation, "client_ids": ["app-b"]}),
		},
		ts(T0),
	)
}

// FR-053: lectura por origen, tipo y clave de correlación de la carga
pub async fn correlation_finds_events_by_origin_type_and_id_including_the_own_transaction(
	stores: &Stores,
) {
	let kind = EventType::parse("revocacion").unwrap();
	let committed = correlated(1, OriginContext::Authorization, "revocacion", "c-1");
	let mut tx = stores.uow.begin().await.unwrap();
	tx.central_events()
		.insert_if_absent(&committed)
		.await
		.unwrap();
	tx.central_events()
		.insert_if_absent(&correlated(
			2,
			OriginContext::Authorization,
			"revocacion",
			"c-2",
		))
		.await
		.unwrap();
	tx.central_events()
		.insert_if_absent(&correlated(
			3,
			OriginContext::Authentication,
			"revocacion",
			"c-1",
		))
		.await
		.unwrap();
	tx.central_events()
		.insert_if_absent(&correlated(
			4,
			OriginContext::Authorization,
			"otro_tipo",
			"c-1",
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	// uno más, solo visible en esta transacción
	tx.central_events()
		.insert_if_absent(&correlated(
			5,
			OriginContext::Authorization,
			"revocacion",
			"c-1",
		))
		.await
		.unwrap();
	let found = tx
		.correlated_events()
		.with_correlation(
			OriginContext::Authorization,
			std::slice::from_ref(&kind),
			"c-1",
		)
		.await
		.unwrap();
	let mut ids: Vec<String> = found
		.iter()
		.map(|e| e.source_event_id().as_str().to_owned())
		.collect();
	ids.sort();
	assert_eq!(
		ids,
		[
			event_id(1).as_str().to_owned(),
			event_id(5).as_str().to_owned()
		]
	);
	assert!(
		tx.correlated_events()
			.with_correlation(
				OriginContext::Authorization,
				std::slice::from_ref(&kind),
				"no-existe"
			)
			.await
			.unwrap()
			.is_empty()
	);
	assert!(
		tx.correlated_events()
			.with_correlation(OriginContext::Authorization, &[], "c-1")
			.await
			.unwrap()
			.is_empty()
	);
}

struct OkSigner;

#[async_trait::async_trait]
impl SetSigner for OkSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		Ok(format!("jws.{}", claims.len()))
	}
}

// US-014: de punta a punta por el suscriptor sobre el almacenamiento real
pub async fn a_signal_goes_from_the_subscriber_to_a_signed_pending_set(stores: &Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	let stream = Stream::create(
		client("app-a"),
		Delivery::new(DeliveryMethod::Poll, None).unwrap(),
		RequestedEvents::parse(["session-revoked"]).unwrap(),
		ts(T0 - 10),
	);
	assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
	tx.commit().await.unwrap();

	let clock = Arc::new(ManualClock::new(ts(T0)));
	let audit = Arc::new(RecordingAuditTrail::new());
	let rules = SignalRules::none()
		.with_session_revocation(["test.authz.session_revoked"])
		.unwrap();
	let signing = Arc::new(SetSigning::new(
		stores.pending_sets.clone(),
		Arc::new(OkSigner),
		audit.clone(),
		clock.clone(),
	));
	let eligibility = Arc::new(StaticClientEligibility::new([&client("app-a")]));
	let generator = Arc::new(GenerateSignals::new(
		rules.clone(),
		"https://idp.yimall.co",
		Arc::new(StaticClientMembership::empty()),
		eligibility,
		signing,
		audit,
	));
	let subscriber = CentralCopySubscriber::new(
		OriginContext::Authorization,
		ApprovedTypes::new(rules.types_for(OriginContext::Authorization)),
		stores.uow.clone(),
		clock,
	)
	.with_signals(generator);
	let message = OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: "test.authz.session_revoked".to_owned(),
			aggregate_type: "x".to_owned(),
			aggregate_id: "x".to_owned(),
			payload: json!({"sub": SUB_A, "client_id": "app-a"}),
			occurred_at: Timestamp::from_epoch_secs(T0 - 3),
		},
	);
	subscriber.ingest(&message).await.unwrap();
	subscriber.ingest(&message).await.unwrap();

	let sets = stores
		.pending_sets
		.deliverable_for_client(&client("app-a"), 10)
		.await
		.unwrap();
	assert_eq!(sets.len(), 1, "idempotente y firmado");
	let claims: serde_json::Value = serde_json::from_str(sets[0].claims()).unwrap();
	assert_eq!(claims["aud"], "app-a");
	assert_eq!(claims["iss"], "https://idp.yimall.co");
	assert!(sets[0].jws().unwrap().starts_with("jws."));
}

// Dos ejecutores a la vez nunca se llevan el mismo SET
pub async fn concurrent_claims_never_share_a_set(stores: &Stores) {
	let sets: Vec<PendingSet> = (0..20)
		.map(|n| set(&format!("jti-{n:02}"), "app-a", T0))
		.collect();
	insert(stores, &sets).await;
	let mut tasks = Vec::new();
	for _ in 0..4 {
		let store = stores.pending_sets.clone();
		tasks.push(tokio::spawn(async move {
			store.claim_unsigned_due(ts(T0), 20).await.unwrap()
		}));
	}
	let mut taken: Vec<String> = Vec::new();
	for task in tasks {
		taken.extend(
			task.await
				.unwrap()
				.iter()
				.map(|s| s.jti().as_str().to_owned()),
		);
	}
	let total = taken.len();
	taken.sort();
	taken.dedup();
	assert_eq!(total, 20, "todos tomados");
	assert_eq!(taken.len(), 20, "sin repetidos");
}

async fn add_stream(stores: &Stores, client_id: &str, push: bool, paused: bool) {
	let delivery = if push {
		Delivery::new(
			DeliveryMethod::Push,
			Some(DeliveryEndpoint::parse("https://fletes.co/ssf").unwrap()),
		)
	} else {
		Delivery::new(DeliveryMethod::Poll, None)
	}
	.unwrap();
	let mut stream = Stream::create(
		client(client_id),
		delivery,
		RequestedEvents::parse(["session-revoked"]).unwrap(),
		ts(T0 - 10),
	);
	if paused {
		stream
			.request_status(StreamStatus::Paused, ts(T0 - 5))
			.unwrap();
	}
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
	tx.commit().await.unwrap();
}

async fn sign(stores: &Stores, jti: &str) {
	let mut set = get(stores, jti).await.unwrap();
	set.attach_signature(format!("jws.{jti}")).unwrap();
	stores.pending_sets.save(&set).await.unwrap();
}

// FR-058, FR-059: los datos de entrega push persisten
pub async fn push_delivery_state_persists(stores: &Stores) {
	insert(stores, &[set("j1", "app-a", T0)]).await;
	sign(stores, "j1").await;
	let mut read = get(stores, "j1").await.unwrap();
	assert_eq!(read.delivery_attempts(), 0);
	assert_eq!(read.next_delivery_attempt_at(), None);
	read.record_push_failure(ts(T0 + 10)).unwrap();
	read.record_push_failure(ts(T0 + 11)).unwrap();
	stores.pending_sets.save(&read).await.unwrap();
	let read = get(stores, "j1").await.unwrap();
	assert_eq!(read.delivery_attempts(), 2);
	assert_eq!(read.next_delivery_attempt_at(), Some(ts(T0 + 11 + 2)));
}

// FR-058, FR-059, FR-051: la toma push solo entrega SETs firmados y
// pendientes de streams push habilitados y debidos, del más antiguo, y los
// arrienda
pub async fn claiming_push_leases_signed_sets_of_enabled_push_streams(stores: &Stores) {
	add_stream(stores, "app-push", true, false).await;
	add_stream(stores, "app-pausa", true, true).await;
	add_stream(stores, "app-poll", false, false).await;
	insert(
		stores,
		&[
			set("nuevo", "app-push", T0 + 5),
			set("viejo", "app-push", T0),
			set("sin-firma", "app-push", T0),
			set("pausa", "app-pausa", T0),
			set("poll", "app-poll", T0),
			set("huerfano", "app-sin-stream", T0),
			set("resuelto", "app-push", T0),
		],
	)
	.await;
	for jti in ["nuevo", "viejo", "pausa", "poll", "huerfano", "resuelto"] {
		sign(stores, jti).await;
	}
	let mut resolved = get(stores, "resuelto").await.unwrap();
	resolved.mark_delivered(ts(T0 + 1)).unwrap();
	stores.pending_sets.save(&resolved).await.unwrap();

	let now = ts(T0 + 10);
	let first = stores.pending_sets.claim_push_due(now, 1).await.unwrap();
	let ids: Vec<&str> = first.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["viejo"], "límite y más antiguo primero");
	let second = stores.pending_sets.claim_push_due(now, 10).await.unwrap();
	let ids: Vec<&str> = second.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["nuevo"], "el arrendado no se vuelve a tomar");
	assert!(
		stores
			.pending_sets
			.claim_push_due(now, 10)
			.await
			.unwrap()
			.is_empty()
	);
	// el arrendamiento vence
	let later = ts(10 + T0 + SET_DELIVERY_LEASE_SECS);
	let again = stores.pending_sets.claim_push_due(later, 10).await.unwrap();
	assert_eq!(again.len(), 2);
	// un reintento programado en el futuro no es debido
	let mut failed = get(stores, "viejo").await.unwrap();
	failed.record_push_failure(later).unwrap();
	stores.pending_sets.save(&failed).await.unwrap();
	let none = stores.pending_sets.claim_push_due(later, 10).await.unwrap();
	assert!(none.iter().all(|s| s.jti().as_str() != "viejo"));
	let due = stores
		.pending_sets
		.claim_push_due(failed.next_delivery_attempt_at().unwrap(), 10)
		.await
		.unwrap();
	assert!(due.iter().any(|s| s.jti().as_str() == "viejo"));
}

// FR-058: dos ejecutores concurrentes no toman el mismo SET push
pub async fn concurrent_push_claims_never_share_a_set(stores: &Stores) {
	add_stream(stores, "app-push", true, false).await;
	let sets: Vec<PendingSet> = (0..20)
		.map(|n| set(&format!("jti-{n:02}"), "app-push", T0))
		.collect();
	insert(stores, &sets).await;
	for n in 0..20 {
		sign(stores, &format!("jti-{n:02}")).await;
	}
	let mut tasks = Vec::new();
	for _ in 0..4 {
		let store = stores.pending_sets.clone();
		tasks.push(tokio::spawn(async move {
			store.claim_push_due(ts(T0), 20).await.unwrap()
		}));
	}
	let mut taken: Vec<String> = Vec::new();
	for task in tasks {
		taken.extend(
			task.await
				.unwrap()
				.iter()
				.map(|s| s.jti().as_str().to_owned()),
		);
	}
	let total = taken.len();
	taken.sort();
	taken.dedup();
	assert_eq!(total, 20, "todos tomados");
	assert_eq!(taken.len(), 20, "sin repetidos");
}

// FR-062: los SETs poll vencidos son los firmados y pendientes de streams
// poll generados en o antes del corte
pub async fn poll_expiry_lists_signed_pending_sets_of_poll_streams(stores: &Stores) {
	add_stream(stores, "app-poll", false, false).await;
	add_stream(stores, "app-push", true, false).await;
	insert(
		stores,
		&[
			set("viejo", "app-poll", T0),
			set("justo", "app-poll", T0 + 100),
			set("nuevo", "app-poll", T0 + 101),
			set("sin-firma", "app-poll", T0),
			set("push", "app-push", T0),
			set("resuelto", "app-poll", T0),
		],
	)
	.await;
	for jti in ["viejo", "justo", "nuevo", "push", "resuelto"] {
		sign(stores, jti).await;
	}
	let mut resolved = get(stores, "resuelto").await.unwrap();
	resolved.mark_delivered(ts(T0 + 1)).unwrap();
	stores.pending_sets.save(&resolved).await.unwrap();
	let found = stores
		.pending_sets
		.poll_expired(ts(T0 + 100), 10)
		.await
		.unwrap();
	let ids: Vec<&str> = found.iter().map(|s| s.jti().as_str()).collect();
	assert_eq!(ids, ["viejo", "justo"]);
	let limited = stores
		.pending_sets
		.poll_expired(ts(T0 + 100), 1)
		.await
		.unwrap();
	assert_eq!(limited.len(), 1);
}
