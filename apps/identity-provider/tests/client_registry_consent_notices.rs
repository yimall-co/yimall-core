//! Avisos a `consent-and-grants` (US-023: FR-097, FR-098, FR-099).

mod common;

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use async_trait::async_trait;
use common::{Fixture, web_body};
use identity_provider::client_registry::application::ConsentNoticeSubscriber;
use identity_provider::client_registry::application::ports::ConsentNotices;
use identity_provider::client_registry::domain::{ClientId, TrustLevel};
use identity_provider::outbox::{
	EventId, OutboxMessage, OutboxRelay, OutboxSubscriber, SubscriberError, SubscriberRegistry,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};

const T0: i64 = 2_000_000_000;

/// `consent-and-grants` de prueba: anota lo que confirma.
#[derive(Default)]
struct Consent {
	down: AtomicBool,
	calls: AtomicI64,
	confirmed: Mutex<Vec<(String, Option<TrustLevel>)>>,
	events: Mutex<Vec<String>>,
}

impl Consent {
	fn answer(
		&self,
		event: &EventId,
		client: &ClientId,
		level: Option<TrustLevel>,
	) -> Result<(), DomainError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("consent-and-grants no responde"));
		}
		self.confirmed
			.lock()
			.unwrap()
			.push((client.as_str().to_owned(), level));
		self.events.lock().unwrap().push(event.as_str().to_owned());
		Ok(())
	}

	fn confirmed(&self) -> Vec<(String, Option<TrustLevel>)> {
		self.confirmed.lock().unwrap().clone()
	}
}

#[async_trait]
impl ConsentNotices for Consent {
	async fn client_revoked(&self, event: &EventId, client: &ClientId) -> Result<(), DomainError> {
		self.answer(event, client, None)
	}

	async fn trust_level_changed(
		&self,
		event: &EventId,
		client: &ClientId,
		level: TrustLevel,
	) -> Result<(), DomainError> {
		self.answer(event, client, Some(level))
	}
}

struct World {
	fx: Fixture,
	consent: Arc<Consent>,
	now: Arc<AtomicI64>,
	relay: OutboxRelay,
}

fn world() -> World {
	let fx = Fixture::new();
	let consent = Arc::new(Consent::default());
	let now = Arc::new(AtomicI64::new(T0));
	let clock = now.clone();
	let relay = OutboxRelay::new(
		Arc::new(fx.store.outbox()),
		ConsentNoticeSubscriber::register(consent.clone(), SubscriberRegistry::new()),
		Arc::new(move || Timestamp::from_epoch_secs(clock.load(Ordering::SeqCst))),
	);
	World {
		fx,
		consent,
		now,
		relay,
	}
}

impl World {
	async fn deliver(&self) {
		while self.relay.poll_once().await.expect("relay").progress() {}
	}
}

// FR-097: la revocación del administrador y la eliminación propia avisan con el
// client_id; FR-098: el cambio de nivel, además, con el nivel nuevo
#[tokio::test]
async fn fr097_fr098_revocations_and_level_changes_are_notified() {
	let w = world();
	let (revoked, _) = w.fx.registered_client(&web_body()).await;
	let (deleted, rat) = w.fx.registered_client(&web_body()).await;
	w.fx.promote(&revoked).await;
	w.fx.demote(&revoked).await;
	w.fx.revoke(&revoked).await;
	w.fx.remove(&deleted, Some(&rat)).await.expect("se elimina");
	w.deliver().await;

	let of = |id: &str| -> Vec<Option<TrustLevel>> {
		let confirmed = w.consent.confirmed();
		confirmed
			.into_iter()
			.filter(|(client, _)| client == id)
			.map(|(_, level)| level)
			.collect()
	};
	assert_eq!(
		of(&revoked),
		[
			Some(TrustLevel::FirstParty),
			Some(TrustLevel::ThirdParty),
			None
		]
	);
	assert_eq!(of(&deleted), [None]);
	// cada aviso lleva el identificador de su evento, para descartar repetidos
	let mut events = w.consent.events.lock().unwrap().clone();
	events.sort_unstable();
	events.dedup();
	assert_eq!(events.len(), 4);
}

// FR-097, FR-098: ninguna otra operación avisa
#[tokio::test]
async fn other_operations_are_not_notified() {
	let w = world();
	let (id, _) = w.fx.registered_client(&web_body()).await;
	w.fx.suspend(&id).await;
	w.fx.reactivate(&id).await;
	w.fx.rotate(&id).await;
	w.deliver().await;
	assert_eq!(w.consent.calls.load(Ordering::SeqCst), 0);
}

// FR-099: reintentos a 1 s, duplicando hasta 5 minutos, sin límite, hasta que
// se confirme; confirmado, no se repite
#[tokio::test]
async fn fr099_an_unconfirmed_notice_is_retried_until_it_is_confirmed() {
	let w = world();
	let (id, _) = w.fx.registered_client(&web_body()).await;
	w.consent.down.store(true, Ordering::SeqCst);
	w.fx.revoke(&id).await;
	let calls = || w.consent.calls.load(Ordering::SeqCst);
	w.deliver().await;
	assert_eq!(calls(), 1);
	let mut expected = 1;
	for wait in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300] {
		w.now.fetch_add(wait - 1, Ordering::SeqCst);
		w.deliver().await;
		assert_eq!(calls(), expected, "antes de {wait} s");
		w.now.fetch_add(1, Ordering::SeqCst);
		w.deliver().await;
		expected += 1;
		assert_eq!(calls(), expected, "a los {wait} s");
	}
	assert!(w.consent.confirmed().is_empty());

	w.consent.down.store(false, Ordering::SeqCst);
	w.now.fetch_add(300, Ordering::SeqCst);
	w.deliver().await;
	assert_eq!(w.consent.confirmed(), [(id, None)]);
	w.now.fetch_add(3600, Ordering::SeqCst);
	w.deliver().await;
	assert_eq!(calls(), expected + 1);
}

fn message(event_type: &str, payload: Value) -> OutboxMessage {
	OutboxMessage {
		seq: 1,
		event_id: EventId::generate().unwrap(),
		schema_version: 1,
		event_type: event_type.to_owned(),
		aggregate_type: "client".to_owned(),
		aggregate_id: "c-1".to_owned(),
		payload,
		occurred_at: Timestamp::from_epoch_secs(T0),
	}
}

// ADR-004: una carga ilegible se aparta en lugar de reintentarse para siempre,
// y el motivo no la cita
#[tokio::test]
async fn an_unreadable_payload_is_permanent_and_is_not_quoted() {
	let consent = Arc::new(Consent::default());
	let subscriber = ConsentNoticeSubscriber::new(consent.clone());
	for (event_type, payload) in [
		("client_revoked", json!({"client_id": 7, "x": "dato-ajeno"})),
		("client_promoted", json!({"client_id": "c-1"})),
		(
			"client_demoted",
			json!({"client_id": "c-1", "trust_level": "dato-ajeno"}),
		),
	] {
		let failed = subscriber.handle(&message(event_type, payload)).await;
		let Err(SubscriberError::Permanent(reason)) = failed else {
			panic!("{event_type}: {failed:?}");
		};
		assert!(!reason.contains("dato-ajeno"), "{reason}");
	}
	assert_eq!(consent.calls.load(Ordering::SeqCst), 0);
}
