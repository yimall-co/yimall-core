//! Characterization of the PostgreSQL adapters of `authentication`: what the
//! contract suite does not cover (relay claiming and resolution, audit round
//! trip and filters, exact upsert column sets, purge batching). Skipped without
//! `TEST_DATABASE_URL`.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;

use backends::PgBackend;
use identity_provider::authentication::application::ports::AuditEventFilter;
use identity_provider::authentication::domain::{
	Acr, AdministratorId, AuditKind, AuthnAuditEvent, BrowserIdHash, CloseCause, RequestContext,
	RestoredSession, Session, SessionCookieHash, SessionId, SessionSlot, SourceIp,
	StoredAuditEvent, Subject, UserAgent,
};
use identity_provider::outbox::{EventId, NewOutboxMessage};
use identity_provider::shared_kernel::Timestamp;
use serde_json::json;

const BASE: i64 = 1_800_000_000;
const UUID_A: &str = "00000000-0000-4000-8000-00000000000a";
const UUID_B: &str = "00000000-0000-4000-8000-00000000000b";

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(BASE + offset)
}

fn sub(n: u8) -> Subject {
	Subject::restore(&format!("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a{n:02x}")).unwrap()
}

fn sid(c: char) -> SessionId {
	SessionId::restore(&c.to_string().repeat(43)).unwrap()
}

fn message(event_type: &str, aggregate: &str, n: i64) -> NewOutboxMessage {
	NewOutboxMessage {
		schema_version: 2,
		event_type: event_type.to_owned(),
		aggregate_type: "session".to_owned(),
		aggregate_id: aggregate.to_owned(),
		payload: json!({ "n": n }),
		occurred_at: at(n),
	}
}

async fn enqueue(backend: &PgBackend, messages: Vec<NewOutboxMessage>) -> Vec<EventId> {
	let uow = backend.stores().uow;
	let mut tx = uow.begin().await.unwrap();
	let mut ids = Vec::new();
	for message in messages {
		ids.push(tx.outbox().enqueue(message).await.unwrap());
	}
	tx.commit().await.unwrap();
	ids
}

#[tokio::test(flavor = "multi_thread")]
async fn the_relay_claims_only_the_head_of_each_aggregate_and_skips_locked_rows() {
	let Some(backend) = PgBackend::connect_or_skip("relay_claim").await else {
		return;
	};
	let store = backend.stores().outbox;
	let ids = enqueue(
		&backend,
		vec![
			message("ignored", "a", 0),
			message("wanted", "a", 1),
			message("wanted", "a", 2),
			message("other", "b", 3),
			message("wanted", "b", 4),
			message("wanted", "c", 5),
		],
	)
	.await;
	let types = vec!["wanted".to_owned(), "other".to_owned()];
	let claimed = |messages: &[identity_provider::outbox::PendingMessage]| {
		messages
			.iter()
			.map(|p| p.message.event_id.clone())
			.collect::<Vec<_>>()
	};

	let batch = store.begin_batch(&types, &[], 10).await.unwrap();
	// the type without subscribers does not block; the later ones wait
	assert_eq!(
		claimed(batch.messages()),
		[ids[1].clone(), ids[3].clone(), ids[5].clone()]
	);
	let first = &batch.messages()[0].message;
	assert_eq!(first.schema_version, 2);
	assert_eq!(first.payload, json!({ "n": 1 }));
	assert_eq!(first.occurred_at, at(1));
	assert_eq!(first.aggregate_type, "session");
	assert_eq!(first.aggregate_id, "a");
	// a second instance skips the locked heads and does not overtake them
	let second = store.begin_batch(&types, &[], 10).await.unwrap();
	assert!(second.messages().is_empty());
	second.rollback().await.unwrap();
	batch.rollback().await.unwrap();

	// an excluded head keeps blocking its aggregate; the limit applies after it
	let batch = store
		.begin_batch(&types, std::slice::from_ref(&ids[1]), 1)
		.await
		.unwrap();
	assert_eq!(claimed(batch.messages()), [ids[3].clone()]);
	batch.rollback().await.unwrap();

	let none = store.begin_batch(&[], &[], 10).await.unwrap();
	assert!(none.messages().is_empty());
	none.commit().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_relay_records_confirmations_failures_and_removals() {
	let Some(backend) = PgBackend::connect_or_skip("relay_resolution").await else {
		return;
	};
	let store = backend.stores().outbox;
	let ids = enqueue(
		&backend,
		vec![message("wanted", "a", 1), message("wanted", "b", 2)],
	)
	.await;
	let types = vec!["wanted".to_owned()];

	let mut batch = store.begin_batch(&types, &[], 10).await.unwrap();
	batch.confirm(&ids[0], "one", at(10)).await.unwrap();
	// a duplicate confirmation is ignored and the transaction stays usable
	batch.confirm(&ids[0], "one", at(11)).await.unwrap();
	batch
		.set_aside(&ids[0], "two", "broken", at(12))
		.await
		.unwrap();
	batch
		.set_aside(&ids[0], "two", "again", at(13))
		.await
		.unwrap();
	batch.commit().await.unwrap();

	let pending = store.pending().await.unwrap();
	assert_eq!(pending.len(), 2);
	assert_eq!(pending[0].message.event_id, ids[0]);
	assert!(pending[0].message.seq < pending[1].message.seq);
	let mut resolved = pending[0].resolved.clone();
	resolved.sort();
	assert_eq!(resolved, ["one", "two"]);
	assert!(pending[1].resolved.is_empty());
	assert_eq!(
		backend
			.count(&format!(
				"SELECT count(*) FROM outbox_confirmations WHERE \
				 (subscriber = 'one' AND outcome = 'delivered' AND confirmed_at = to_timestamp({a})) \
				 OR (subscriber = 'two' AND outcome = 'set_aside' AND confirmed_at = to_timestamp({b}))",
				a = BASE + 10,
				b = BASE + 12
			))
			.await,
		2
	);

	let failed = store.failed().await.unwrap();
	assert_eq!(failed.len(), 1);
	let failed = &failed[0];
	assert_eq!(failed.event_id, ids[0]);
	assert_eq!(failed.subscriber, "two");
	assert_eq!(failed.schema_version, 2);
	assert_eq!(failed.event_type, "wanted");
	assert_eq!(failed.aggregate_type, "session");
	assert_eq!(failed.aggregate_id, "a");
	assert_eq!(failed.payload, json!({ "n": 1 }));
	assert_eq!(failed.occurred_at, at(1));
	assert_eq!(failed.reason, "broken");
	assert_eq!(failed.failed_at, at(12));

	let mut batch = store.begin_batch(&types, &[], 10).await.unwrap();
	batch.remove(&ids[0]).await.unwrap();
	batch.commit().await.unwrap();
	assert_eq!(store.pending().await.unwrap().len(), 1);
	assert_eq!(
		backend
			.count("SELECT count(*) FROM outbox_confirmations")
			.await,
		0
	);
	assert_eq!(store.failed().await.unwrap().len(), 1);
}

fn event(kind: AuditKind, subject: u8, occurred: i64, source: &str) -> AuthnAuditEvent {
	AuthnAuditEvent::restore(StoredAuditEvent {
		kind,
		subject: Some(sub(subject)),
		client_id: Some("client-1".to_owned()),
		sid: Some(sid('a')),
		cause: (kind == AuditKind::SessionClosed).then(|| "logout".to_owned()),
		administrator: None,
		ip: Some(SourceIp::new("2001:db8::1".parse().unwrap())),
		user_agent: UserAgent::restore("agent/1"),
		occurred_at: at(occurred),
		source_event_id: Some(source.to_owned()),
	})
}

#[tokio::test(flavor = "multi_thread")]
async fn the_audit_trail_round_trips_filters_and_breaks_ties_by_recording() {
	let Some(backend) = PgBackend::connect_or_skip("audit_round_trip").await else {
		return;
	};
	let stores = backend.stores();
	let login = event(AuditKind::LoginSucceeded, 1, 10, UUID_A);
	let closed = event(AuditKind::SessionClosed, 2, 10, UUID_B);
	let queried = AuthnAuditEvent::restore(StoredAuditEvent {
		kind: AuditKind::AuditQueried,
		subject: None,
		client_id: None,
		sid: None,
		cause: None,
		administrator: Some(AdministratorId::parse("root").unwrap()),
		ip: None,
		user_agent: None,
		occurred_at: at(20),
		source_event_id: None,
	});
	let mut tx = stores.uow.begin().await.unwrap();
	for e in [&login, &closed, &queried] {
		tx.audit().append(e).await.unwrap();
	}
	tx.commit().await.unwrap();

	let search = |filter: AuditEventFilter, page: u32| {
		let audit = stores.audit.clone();
		async move { audit.search(&filter, page).await.unwrap() }
	};
	let all = search(AuditEventFilter::default(), 0).await;
	assert!(!all.has_more);
	assert_eq!(all.events, [queried, closed.clone(), login.clone()]);
	let by_subject = search(
		AuditEventFilter {
			subject: Some(sub(1)),
			..AuditEventFilter::default()
		},
		1,
	)
	.await;
	assert_eq!(by_subject.events, std::slice::from_ref(&login));
	let window = search(
		AuditEventFilter {
			from: Some(at(10)),
			to: Some(at(10)),
			..AuditEventFilter::default()
		},
		1,
	)
	.await;
	assert_eq!(window.events, [closed.clone(), login]);
	let both = search(
		AuditEventFilter {
			kind: Some(AuditKind::SessionClosed),
			subject: Some(sub(2)),
			..AuditEventFilter::default()
		},
		1,
	)
	.await;
	assert_eq!(both.events, [closed]);
	assert!(
		search(AuditEventFilter::default(), 2)
			.await
			.events
			.is_empty()
	);
}

#[allow(clippy::too_many_arguments)]
fn restored(
	cookie: char,
	subject: u8,
	browser: char,
	slot: u8,
	acr: Acr,
	remember: bool,
	offset: i64,
	closed: Option<(Timestamp, CloseCause)>,
) -> Session {
	Session::restore(RestoredSession {
		sid: sid('s'),
		cookie_hash: SessionCookieHash::restore(&cookie.to_string().repeat(64)).unwrap(),
		sub: sub(subject),
		auth_time: at(offset),
		acr,
		browser: BrowserIdHash::restore(&browser.to_string().repeat(64)).unwrap(),
		slot: SessionSlot::new(slot).unwrap(),
		remember,
		created_at: at(offset),
		last_seen_at: at(offset),
		context: RequestContext::restored(None, UserAgent::restore(&format!("agent/{offset}"))),
		closed,
	})
	.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_a_session_again_updates_every_column_but_the_identity_ones() {
	let Some(backend) = PgBackend::connect_or_skip("session_upsert").await else {
		return;
	};
	let uow = backend.stores().uow;
	let first = restored('a', 1, 'b', 0, Acr::Pwd, false, 0, None);
	let second = restored(
		'c',
		2,
		'd',
		3,
		Acr::Mfa,
		true,
		100,
		Some((at(200), CloseCause::Logout)),
	);
	for session in [&first, &second] {
		let mut tx = uow.begin().await.unwrap();
		tx.sessions().save(session).await.unwrap();
		tx.commit().await.unwrap();
	}
	// `sub`, `slot` and `created_at` keep their first value
	let sql = format!(
		"SELECT count(*) FROM sessions WHERE cookie_hash = '{c}' AND sub = '{s}' \
		 AND browser_id_hash = '{d}' AND slot = 0 AND acr = 'mfa' AND amr = 'pwd,otp,mfa' \
		 AND remember AND auth_time = to_timestamp({auth}) AND created_at = to_timestamp({created}) \
		 AND last_seen_at = to_timestamp({auth}) AND expires_at = to_timestamp({expires}) \
		 AND ip IS NULL AND user_agent = 'agent/100' AND closed_at = to_timestamp({closed}) \
		 AND close_cause = 'logout'",
		c = "c".repeat(64),
		s = sub(1).as_str(),
		d = "d".repeat(64),
		auth = BASE + 100,
		created = BASE,
		expires = second.expires_at().epoch_secs(),
		closed = BASE + 200,
	);
	assert_eq!(backend.count(&sql).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_purge_batch_is_limited_and_skips_rows_held_by_another_transaction() {
	let Some(backend) = PgBackend::connect_or_skip("purge_batch").await else {
		return;
	};
	let uow = backend.stores().uow;
	let browser = BrowserIdHash::restore(&"b".repeat(64)).unwrap();
	let mut tx = uow.begin().await.unwrap();
	for n in 1..=3 {
		tx.known_browsers()
			.save(
				&identity_provider::authentication::domain::KnownBrowser::restore(
					sub(n),
					browser.clone(),
					at(0),
				),
			)
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();
	let late = at(400 * 86_400);
	let mut holder = uow.begin().await.unwrap();
	assert!(
		holder
			.known_browsers()
			.find(&sub(1), &browser)
			.await
			.unwrap()
			.is_some()
	);
	let mut tx = uow.begin().await.unwrap();
	assert_eq!(tx.known_browsers().purge_expired(late, 1).await.unwrap(), 1);
	assert_eq!(
		tx.known_browsers().purge_expired(late, 10).await.unwrap(),
		1
	);
	tx.commit().await.unwrap();
	drop(holder);
	assert_eq!(
		backend.count("SELECT count(*) FROM known_browsers").await,
		1
	);
}
