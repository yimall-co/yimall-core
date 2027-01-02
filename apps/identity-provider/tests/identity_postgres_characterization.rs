//! Characterization of the PostgreSQL adapters of `identity-and-accounts`
//! (ADR-003, ADR-004): the behaviour that the shared contract suites do not
//! pin down (upserted columns, audit filters and order, relay claiming). Run
//! only with `TEST_DATABASE_URL`, each test on its own temporary schema.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use backends::PgBackend;
use harness::{T0, account_with};
use identity_provider::identity_and_accounts::application::ports::{
	AUDIT_PAGE_SIZE, AuditEventFilter,
};
use identity_provider::identity_and_accounts::domain::{
	Account, AccountAuditEvent, AccountId, AccountOrigin, AccountState, AdminRole, Alias,
	AuditActor, AuditKind, BirthDate, Email, EncryptedSecret, FactorKind, NONCE_LEN, PasswordHash,
	PersonName, Phone, Profile, RestoredAccount, RestoredAuditEvent, SecondFactor, SourceIp,
	TermsAcceptance, UserAgent,
};
use identity_provider::outbox::{EventId, NewOutboxMessage, OutboxStore};
use identity_provider::shared_kernel::{DomainError, Timestamp};

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn hash(tag: &str) -> PasswordHash {
	PasswordHash::restore(&format!("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA${tag}")).unwrap()
}

macro_rules! pg_test {
	($name:ident, |$backend:ident| $body:block) => {
		#[tokio::test(flavor = "multi_thread")]
		async fn $name() {
			let Some($backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
				return;
			};
			$body
		}
	};
}

async fn save(backend: &PgBackend, account: &Account) -> Result<(), DomainError> {
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	tx.accounts().save(account).await?;
	tx.commit().await
}

async fn load(backend: &PgBackend, id: &AccountId) -> Account {
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	tx.accounts().find_by_id(id).await.unwrap().expect("cuenta")
}

pg_test!(
	updating_an_account_writes_every_column_but_its_creation,
	|backend| {
		let original = account_with(
			"ana@yimall.co",
			Some("ana.gomez"),
			AccountState::Pending,
			AccountOrigin::SelfRegistration,
		);
		save(&backend, &original).await.unwrap();
		let changed = Account::restore(RestoredAccount {
			id: original.id().clone(),
			state: AccountState::Active,
			origin: AccountOrigin::Invitation,
			email_verified: true,
			admin_role: AdminRole::Granted,
			profile: Profile::restore(
				Email::parse("nueva@yimall.co").unwrap(),
				PersonName::parse("Eva").unwrap(),
				PersonName::parse("Ruiz").unwrap(),
				BirthDate::parse("1985-12-31").unwrap(),
				Some(Alias::parse("Eva.Ruiz").unwrap()),
				Some(Phone::parse("+573009999999").unwrap()),
			),
			password_hash: hash("otra"),
			terms: TermsAcceptance::new("2027-01", at(50)),
			// an update never rewrites the creation instant
			deletion: None,
			created_at: at(40),
			updated_at: at(60),
			password_changed_at: None,
		});
		save(&backend, &changed).await.unwrap();

		let found = load(&backend, original.id()).await;
		assert_eq!(found.state(), AccountState::Active);
		assert_eq!(found.origin(), AccountOrigin::Invitation);
		assert!(found.email_verified());
		assert_eq!(found.admin_role(), AdminRole::Granted);
		assert_eq!(found.email().as_str(), "nueva@yimall.co");
		assert_eq!(found.profile().given_name().as_str(), "Eva");
		assert_eq!(found.profile().family_name().as_str(), "Ruiz");
		assert_eq!(found.profile().birth_date().date().to_iso(), "1985-12-31");
		assert_eq!(found.profile().alias().unwrap().as_str(), "Eva.Ruiz");
		assert_eq!(found.profile().phone().unwrap().as_str(), "+573009999999");
		assert_eq!(found.password_hash(), &hash("otra"));
		assert_eq!(found.terms().version(), "2027-01");
		assert_eq!(found.terms().accepted_at(), at(50));
		assert_eq!(found.created_at(), at(0));
		assert_eq!(found.updated_at(), at(60));
		assert_eq!(
			backend
				.count("SELECT count(*) FROM accounts WHERE alias_key = 'eva.ruiz'")
				.await,
			1
		);
	}
);

pg_test!(
	a_duplicate_email_is_a_conflict_that_aborts_the_transaction,
	|backend| {
		let account = |email| {
			account_with(
				email,
				None,
				AccountState::Pending,
				AccountOrigin::SelfRegistration,
			)
		};
		save(&backend, &account("ana@yimall.co")).await.unwrap();
		let uow = backend.uow();
		let mut tx = uow.begin().await.unwrap();
		assert_eq!(
			tx.accounts().save(&account("ana@yimall.co")).await,
			Err(DomainError::conflict("email"))
		);
		assert!(matches!(
			tx.commit().await,
			Err(DomainError::Unavailable { .. })
		));
	}
);

pg_test!(updating_a_factor_rewrites_its_creation_instant, |backend| {
	let ana = account_with(
		"ana@yimall.co",
		None,
		AccountState::Active,
		AccountOrigin::SelfRegistration,
	);
	save(&backend, &ana).await.unwrap();
	let secret = |tag: u8| EncryptedSecret::seal([tag; NONCE_LEN], &[tag; 36]).unwrap();
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	for (tag, created) in [(1, at(5)), (2, at(30))] {
		tx.second_factors()
			.save(&SecondFactor::begin_totp_enrollment(
				ana.id().clone(),
				secret(tag),
				created,
			))
			.await
			.unwrap();
	}
	let found = tx
		.second_factors()
		.find(ana.id(), FactorKind::Totp)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(found.created_at(), at(30));
	assert_eq!(found.secret().unwrap().as_bytes(), secret(2).as_bytes());
});

fn audit_event(
	kind: AuditKind,
	subject: &AccountId,
	ip: Option<&str>,
	agent: Option<&str>,
	occurred_at: Timestamp,
	source: Option<String>,
) -> AccountAuditEvent {
	AccountAuditEvent::restore(RestoredAuditEvent {
		kind,
		subject: Some(subject.clone()),
		actor: AuditActor::context("authentication").unwrap(),
		ip: ip.map(|ip| SourceIp::new(ip.parse().unwrap())),
		user_agent: agent.map(|raw| UserAgent::restore(raw).unwrap()),
		occurred_at,
		source_event_id: source,
	})
}

pg_test!(the_audit_query_filters_orders_and_paginates, |backend| {
	let (ana, eva) = (
		AccountId::generate().unwrap(),
		AccountId::generate().unwrap(),
	);
	let source = EventId::generate().unwrap().as_str().to_owned();
	let first = audit_event(
		AuditKind::TotpVerified,
		&ana,
		Some("203.0.113.7"),
		Some("agente"),
		at(10),
		Some(source),
	);
	let tie_a = audit_event(AuditKind::TotpRejected, &ana, None, None, at(20), None);
	let tie_b = audit_event(
		AuditKind::TotpVerified,
		&eva,
		Some("2001:db8::1"),
		None,
		at(20),
		None,
	);
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	for event in [&first, &tie_a, &tie_b] {
		tx.audit().append(event).await.unwrap();
	}
	tx.commit().await.unwrap();

	let queries = backend.adapters().audit_queries;
	let search = async |filter: AuditEventFilter| queries.search(&filter, 1).await.unwrap().events;
	let all = AuditEventFilter::default;
	// newest first; same instant: last recorded first
	assert_eq!(
		search(all()).await,
		[tie_b.clone(), tie_a.clone(), first.clone()]
	);
	let by_kind = AuditEventFilter {
		kind: Some(AuditKind::TotpVerified),
		..all()
	};
	assert_eq!(
		search(by_kind.clone()).await,
		[tie_b.clone(), first.clone()]
	);
	let by_subject = AuditEventFilter {
		subject: Some(ana.clone()),
		..all()
	};
	assert_eq!(search(by_subject).await, [tie_a.clone(), first.clone()]);
	let by_ip = AuditEventFilter {
		ip: Some(SourceIp::new("2001:db8::1".parse().unwrap())),
		..all()
	};
	assert_eq!(search(by_ip).await, std::slice::from_ref(&tie_b));
	// both ends of the range are inclusive
	let range = |from, to| AuditEventFilter {
		from: Some(from),
		to: Some(to),
		..all()
	};
	assert_eq!(
		search(range(at(10), at(10))).await,
		std::slice::from_ref(&first)
	);
	assert_eq!(search(range(at(11), at(20))).await.len(), 2);
	let combined = AuditEventFilter {
		subject: Some(ana.clone()),
		from: Some(at(11)),
		..by_kind
	};
	assert!(search(combined).await.is_empty());

	let mut tx = uow.begin().await.unwrap();
	for n in 0..AUDIT_PAGE_SIZE {
		let offset = 100 + i64::try_from(n).unwrap();
		tx.audit()
			.append(&audit_event(
				AuditKind::AccountQueried,
				&ana,
				None,
				None,
				at(offset),
				None,
			))
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();
	let page = queries.search(&all(), 1).await.unwrap();
	assert_eq!((page.events.len(), page.has_more), (AUDIT_PAGE_SIZE, true));
	let second = queries.search(&all(), 2).await.unwrap();
	assert_eq!(second.events, [tie_b, tie_a, first]);
	assert!(!second.has_more);
	// page 0 is read as page 1
	assert_eq!(queries.search(&all(), 0).await.unwrap(), page);
});

fn message(event_type: &str, aggregate: &str) -> NewOutboxMessage {
	NewOutboxMessage {
		schema_version: 3,
		event_type: event_type.to_owned(),
		aggregate_type: "account".to_owned(),
		aggregate_id: aggregate.to_owned(),
		payload: serde_json::json!({ "aggregate": aggregate, "n": [1, 2] }),
		occurred_at: at(7),
	}
}

async fn enqueue(backend: &PgBackend, messages: &[NewOutboxMessage]) -> Vec<EventId> {
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	let mut ids = Vec::new();
	for message in messages {
		ids.push(tx.outbox().enqueue(message.clone()).await.unwrap());
	}
	tx.commit().await.unwrap();
	ids
}

async fn claimed(store: &dyn OutboxStore, exclude: &[EventId], limit: usize) -> Vec<EventId> {
	let types = ["a".to_owned(), "b".to_owned()];
	let batch = store.begin_batch(&types, exclude, limit).await.unwrap();
	let ids = batch
		.messages()
		.iter()
		.map(|pending| pending.message.event_id.clone())
		.collect();
	batch.rollback().await.unwrap();
	ids
}

pg_test!(
	the_relay_claims_only_the_head_of_each_aggregate,
	|backend| {
		let ids = enqueue(
			&backend,
			&[
				// a type without subscribers does not block its aggregate
				message("ignored", "one"),
				message("a", "one"),
				message("b", "one"),
				message("b", "two"),
				message("a", "three"),
			],
		)
		.await;
		let store = backend.adapters().outbox;
		let heads = [ids[1].clone(), ids[3].clone(), ids[4].clone()];
		assert_eq!(claimed(store.as_ref(), &[], 10).await, heads);
		assert_eq!(claimed(store.as_ref(), &[], 2).await, heads[..2]);
		// an excluded head still blocks the later events of its aggregate
		assert_eq!(
			claimed(store.as_ref(), std::slice::from_ref(&ids[1]), 10).await,
			heads[1..]
		);
		let none = store.begin_batch(&[], &[], 10).await.unwrap();
		assert!(none.messages().is_empty());
		none.commit().await.unwrap();

		// what one batch holds, another skips
		let types = ["a".to_owned(), "b".to_owned()];
		let held = store.begin_batch(&types, &[], 1).await.unwrap();
		assert_eq!(claimed(store.as_ref(), &[], 10).await, heads[1..]);
		held.rollback().await.unwrap();
		assert_eq!(claimed(store.as_ref(), &[], 10).await, heads);
	}
);

pg_test!(
	the_relay_records_confirmations_and_set_aside_events,
	|backend| {
		let ids = enqueue(&backend, &[message("a", "one"), message("a", "two")]).await;
		let store = backend.adapters().outbox;
		let types = ["a".to_owned()];
		let mut batch = store.begin_batch(&types, &[], 10).await.unwrap();
		batch.confirm(&ids[0], "uno", at(8)).await.unwrap();
		batch.confirm(&ids[0], "uno", at(9)).await.unwrap();
		batch
			.set_aside(&ids[0], "dos", "motivo", at(10))
			.await
			.unwrap();
		batch
			.set_aside(&ids[0], "dos", "otro", at(11))
			.await
			.unwrap();
		batch.commit().await.unwrap();

		let pending = store.pending().await.unwrap();
		assert_eq!(pending.len(), 2);
		let mut resolved = pending[0].resolved.clone();
		resolved.sort();
		assert_eq!(resolved, ["dos", "uno"]);
		assert!(pending[1].resolved.is_empty());
		let stored = &pending[0].message;
		assert_eq!(stored.event_id, ids[0]);
		assert!(stored.seq < pending[1].message.seq);
		assert_eq!(stored.schema_version, 3);
		assert_eq!(stored.payload, message("a", "one").payload);
		assert_eq!(stored.occurred_at, at(7));
		assert_eq!(
			backend
				.count("SELECT count(*) FROM outbox_confirmations WHERE outcome = 'set_aside'")
				.await,
			1
		);

		let failed = store.failed().await.unwrap();
		assert_eq!(failed.len(), 1, "a repeated set aside changes nothing");
		let failed = &failed[0];
		assert_eq!(failed.event_id, ids[0]);
		assert_eq!(failed.subscriber, "dos");
		assert_eq!(failed.reason, "motivo");
		assert_eq!(failed.schema_version, 3);
		assert_eq!(failed.event_type, "a");
		assert_eq!(failed.aggregate_type, "account");
		assert_eq!(failed.aggregate_id, "one");
		assert_eq!(failed.payload, message("a", "one").payload);
		assert_eq!((failed.occurred_at, failed.failed_at), (at(7), at(10)));

		let mut batch = store.begin_batch(&types, &[], 10).await.unwrap();
		assert_eq!(batch.messages()[0].resolved.len(), 2);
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
);

pg_test!(housekeeping_keeps_what_is_exactly_at_the_limit, |backend| {
	let uow = backend.uow();
	let mut tx = uow.begin().await.unwrap();
	let ip = SourceIp::new("203.0.113.7".parse().unwrap());
	let email = Email::parse("ana@yimall.co").unwrap();
	for offset in [0, 1] {
		tx.registration_attempts()
			.record(&ip, at(offset))
			.await
			.unwrap();
		tx.verification_sends()
			.reserve(&email, at(offset))
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();
	let report = backend
		.adapters()
		.housekeeping
		.purge(at(1), at(1), at(1))
		.await
		.unwrap();
	assert_eq!(
		(
			report.registration_attempts,
			report.verification_sends,
			report.verifications
		),
		(1, 1, 0)
	);
});
