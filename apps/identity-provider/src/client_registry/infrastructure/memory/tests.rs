//! Pruebas del almacén en memoria: transacciones, concurrencia, atomicidad
//! y consultas.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Barrier, Mutex};
use std::thread;
use std::time::Duration;

use super::InMemoryStore;
use crate::client_registry::application::ports::UnitOfWork;
use crate::client_registry::application::queries::ClientQueries;
use crate::client_registry::domain::client::test_support::{
	secret_hash, token_hash, ts, valid_draft, validate,
};
use crate::client_registry::domain::{
	Actor, AuditEvent, AuditEventType, AuditSubject, Client, ClientId, ClientStatus,
	InitialAccessToken, InitialAccessTokenId, RegistrationData, RegistrationOrigin,
	RegistrationRateLimit,
};
use crate::shared_kernel::DomainError;

const ID_A: &str = "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d";
const ID_B: &str = "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8";

fn client(id: &str, issued_at: i64) -> Client {
	Client::register(RegistrationData {
		client_id: ClientId::parse(id).unwrap(),
		metadata: validate(valid_draft()).unwrap(),
		origin: RegistrationOrigin::Open,
		secret_hash: Some(secret_hash(1)),
		registration_token_hash: token_hash(1),
		issued_at: ts(issued_at),
	})
	.unwrap()
}

fn iat_id() -> InitialAccessTokenId {
	InitialAccessTokenId::parse("iat-0042").unwrap()
}

fn token(seed: u8) -> InitialAccessToken {
	InitialAccessToken::issue(iat_id(), token_hash(seed), ts(1000))
}

fn audit_event(secs: i64, event_type: AuditEventType) -> AuditEvent {
	AuditEvent::new(
		event_type,
		ts(secs),
		Actor::Administrator,
		AuditSubject::Client(ClientId::parse(ID_A).unwrap()),
	)
}

fn ip(raw: &str) -> IpAddr {
	raw.parse().unwrap()
}

/// Almacén con un cliente confirmado.
async fn store_with_client(id: &str) -> InMemoryStore {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(id, 1000)).await.unwrap();
	tx.commit().await.unwrap();
	store
}

/// Almacén con un initial access token sin usar y su hash `token_hash(7)`.
async fn store_with_token() -> InMemoryStore {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.initial_access_tokens().insert(&token(7)).await.unwrap();
	tx.commit().await.unwrap();
	store
}

#[tokio::test]
async fn the_store_is_send_and_sync_and_clones_share_state() {
	fn assert_send_sync<T: Send + Sync>() {}
	assert_send_sync::<InMemoryStore>();
	let store = store_with_client(ID_A).await;
	let clone = store.clone();
	assert_eq!(clone.list_clients().await.unwrap().len(), 1);
}

// FR-001: lo confirmado se ve en transacciones nuevas
#[tokio::test]
async fn committed_writes_are_visible_to_later_transactions() {
	let store = store_with_client(ID_A).await;
	let mut tx = store.begin().await.unwrap();
	let stored = tx
		.clients()
		.get(&ClientId::parse(ID_A).unwrap())
		.await
		.unwrap();
	assert!(stored.is_some());
}

// Una transacción ve sus propias escrituras; las consultas, solo lo confirmado
#[tokio::test]
async fn a_transaction_sees_its_own_writes_but_queries_only_see_committed_state() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(ID_A, 1000)).await.unwrap();
	assert!(
		tx.clients()
			.get(&ClientId::parse(ID_A).unwrap())
			.await
			.unwrap()
			.is_some()
	);
	assert!(
		store.list_clients().await.unwrap().is_empty(),
		"no confirmado, no visible"
	);
	tx.commit().await.unwrap();
	assert_eq!(store.list_clients().await.unwrap().len(), 1);
}

// SPEC sección 13: soltar la transacción sin confirmar no guarda nada
#[tokio::test]
async fn dropping_a_transaction_without_commit_rolls_everything_back() {
	let store = store_with_token().await;
	{
		let mut tx = store.begin().await.unwrap();
		let mut found = tx
			.initial_access_tokens()
			.find_by_hash(&token_hash(7))
			.await
			.unwrap()
			.unwrap();
		found.consume(ts(2000)).unwrap();
		tx.initial_access_tokens().save(&found).await.unwrap();
		tx.clients().insert(&client(ID_A, 2000)).await.unwrap();
		tx.audit()
			.append(audit_event(2000, AuditEventType::ClientRegistered))
			.await
			.unwrap();
		tx.registration_attempts()
			.record_completed(ip("203.0.113.10"), ts(2000))
			.await
			.unwrap();
	}
	assert_nothing_persisted_from_the_attempt(&store).await;
}

// SPEC sección 13 / FR-001 / FR-009 / FR-087: si falla el almacenamiento al
// confirmar, no hay cliente, el token no queda usado y no hay evento
#[tokio::test]
async fn fr009_a_failed_commit_leaves_no_client_no_consumed_token_and_no_audit() {
	let store = store_with_token().await;
	store.fail_next_commit();
	let mut tx = store.begin().await.unwrap();
	let mut found = tx
		.initial_access_tokens()
		.find_by_hash(&token_hash(7))
		.await
		.unwrap()
		.unwrap();
	found.consume(ts(2000)).unwrap();
	tx.initial_access_tokens().save(&found).await.unwrap();
	tx.clients().insert(&client(ID_A, 2000)).await.unwrap();
	tx.audit()
		.append(audit_event(2000, AuditEventType::ClientRegistered))
		.await
		.unwrap();
	tx.registration_attempts()
		.record_completed(ip("203.0.113.10"), ts(2000))
		.await
		.unwrap();

	let result = tx.commit().await;
	assert!(
		matches!(result, Err(DomainError::Unavailable { .. })),
		"{result:?}"
	);
	assert_nothing_persisted_from_the_attempt(&store).await;
}

async fn assert_nothing_persisted_from_the_attempt(store: &InMemoryStore) {
	assert!(
		store.list_clients().await.unwrap().is_empty(),
		"sin cliente"
	);
	assert!(
		store.list_audit_events().await.unwrap().is_empty(),
		"sin auditoría"
	);
	let mut tx = store.begin().await.unwrap();
	let stored = tx
		.initial_access_tokens()
		.get(&iat_id())
		.await
		.unwrap()
		.unwrap();
	assert!(stored.used_at().is_none(), "el token no queda usado");
	assert!(
		tx.registration_attempts()
			.completed_since(ip("203.0.113.10"), ts(0))
			.await
			.unwrap()
			.is_empty(),
		"sin intento registrado"
	);
}

// El fallo simulado es de un solo uso
#[tokio::test]
async fn fail_next_commit_only_affects_the_next_commit() {
	let store = InMemoryStore::new();
	store.fail_next_commit();
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(ID_A, 1000)).await.unwrap();
	assert!(tx.commit().await.is_err());

	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(ID_A, 1000)).await.unwrap();
	assert!(tx.commit().await.is_ok());
	assert_eq!(store.list_clients().await.unwrap().len(), 1);
}

// FR-009 / FR-010: de muchos registros concurrentes con el mismo token solo
// uno gana; el resto recibe `Unauthenticated`
#[tokio::test(flavor = "multi_thread")]
async fn fr009_fr010_a_token_is_consumed_by_exactly_one_of_many_concurrent_registrations() {
	const THREADS: usize = 8;
	let store = store_with_token().await;
	let barrier = Barrier::new(THREADS);
	let hash = token_hash(7);

	let handle = tokio::runtime::Handle::current();
	let outcomes: Vec<Result<(), DomainError>> = thread::scope(|scope| {
		let handles: Vec<_> = (0..THREADS)
			.map(|n| {
				let (store, barrier, hash) = (&store, &barrier, &hash);
				let handle = &handle;
				scope.spawn(move || {
					handle.block_on(async {
						barrier.wait();
						let mut tx = store.begin().await?;
						let mut found = tx
							.initial_access_tokens()
							.find_by_hash(hash)
							.await?
							.ok_or_else(|| DomainError::unauthenticated("no existe"))?;
						found.consume(ts(2000))?;
						tx.initial_access_tokens().save(&found).await?;
						tx.clients()
							.insert(&client(&format!("{n:a>32}"), 2000))
							.await?;
						tx.commit().await
					})
				})
			})
			.collect();
		handles
			.into_iter()
			.map(|handle| handle.join().unwrap())
			.collect()
	});

	let winners = outcomes.iter().filter(|outcome| outcome.is_ok()).count();
	assert_eq!(winners, 1, "{outcomes:?}");
	for outcome in outcomes.iter().filter(|outcome| outcome.is_err()) {
		assert!(
			matches!(outcome, Err(DomainError::Unauthenticated { .. })),
			"{outcome:?}"
		);
	}
	assert_eq!(
		store.list_clients().await.unwrap().len(),
		1,
		"un solo cliente"
	);
	let mut tx = store.begin().await.unwrap();
	let stored = tx
		.initial_access_tokens()
		.get(&iat_id())
		.await
		.unwrap()
		.unwrap();
	assert!(stored.used_at().is_some());
}

// D-1: las transacciones se serializan; `begin` espera a la abierta
#[tokio::test(flavor = "multi_thread")]
async fn d1_a_second_begin_waits_until_the_open_transaction_ends() {
	let store = InMemoryStore::new();
	let acquired = AtomicBool::new(false);
	let first = store.begin().await.unwrap();
	let handle = tokio::runtime::Handle::current();
	thread::scope(|scope| {
		let waiter = scope.spawn(|| {
			handle.block_on(async {
				let _second = store.begin().await.unwrap();
				acquired.store(true, Ordering::SeqCst);
			})
		});
		thread::sleep(Duration::from_millis(100));
		assert!(
			!acquired.load(Ordering::SeqCst),
			"no debe entrar con otra abierta"
		);
		drop(first);
		waiter.join().unwrap();
	});
	assert!(acquired.load(Ordering::SeqCst));
}

// BR-010: un client_id nunca se reutiliza, ni siquiera revocado
#[tokio::test]
async fn br010_insert_conflicts_on_an_existing_client_id_even_if_revoked() {
	let store = store_with_client(ID_A).await;
	let mut tx = store.begin().await.unwrap();
	assert!(matches!(
		tx.clients().insert(&client(ID_A, 3000)).await,
		Err(DomainError::Conflict { .. })
	));
	let mut stored = tx
		.clients()
		.get(&ClientId::parse(ID_A).unwrap())
		.await
		.unwrap()
		.unwrap();
	stored.revoke(ts(4000), Actor::Administrator).unwrap();
	tx.clients().save(&stored).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = store.begin().await.unwrap();
	assert!(matches!(
		tx.clients().insert(&client(ID_A, 5000)).await,
		Err(DomainError::Conflict { .. })
	));
	drop(tx);
	// Los revocados se conservan (BR-010) y siguen apareciendo en la lista.
	let listed = store.list_clients().await.unwrap();
	assert_eq!(listed.len(), 1);
	assert_eq!(listed[0].status, ClientStatus::Revoked);
}

// Un insert duplicado dentro de la misma transacción también falla
#[tokio::test]
async fn inserting_the_same_client_twice_in_one_transaction_is_a_conflict() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(ID_A, 1000)).await.unwrap();
	assert!(matches!(
		tx.clients().insert(&client(ID_A, 1000)).await,
		Err(DomainError::Conflict { .. })
	));
}

#[tokio::test]
async fn saving_an_unknown_client_or_token_is_not_found() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	assert!(matches!(
		tx.clients().save(&client(ID_A, 1000)).await,
		Err(DomainError::NotFound { .. })
	));
	assert!(matches!(
		tx.initial_access_tokens().save(&token(7)).await,
		Err(DomainError::NotFound { .. })
	));
}

#[tokio::test]
async fn inserting_a_duplicate_token_id_or_hash_is_a_conflict() {
	let store = store_with_token().await;
	let mut tx = store.begin().await.unwrap();
	assert!(matches!(
		tx.initial_access_tokens().insert(&token(8)).await,
		Err(DomainError::Conflict { .. })
	));
	let other_id = InitialAccessToken::issue(
		InitialAccessTokenId::parse("iat-0043").unwrap(),
		token_hash(7),
		ts(1000),
	);
	assert!(matches!(
		tx.initial_access_tokens().insert(&other_id).await,
		Err(DomainError::Conflict { .. })
	));
}

#[tokio::test]
async fn find_by_hash_sees_pending_updates_and_returns_none_for_unknown_hashes() {
	let store = store_with_token().await;
	let mut tx = store.begin().await.unwrap();
	assert!(
		tx.initial_access_tokens()
			.find_by_hash(&token_hash(9))
			.await
			.unwrap()
			.is_none()
	);
	let mut found = tx
		.initial_access_tokens()
		.find_by_hash(&token_hash(7))
		.await
		.unwrap()
		.unwrap();
	found.consume(ts(2000)).unwrap();
	tx.initial_access_tokens().save(&found).await.unwrap();
	let again = tx
		.initial_access_tokens()
		.find_by_hash(&token_hash(7))
		.await
		.unwrap()
		.unwrap();
	assert!(again.used_at().is_some(), "ve la versión pendiente");
}

// D-30: el almacén guarda el estado, no los eventos pendientes
#[tokio::test]
async fn d30_stored_aggregates_carry_no_pending_events() {
	let store = InMemoryStore::new();
	let fresh = client(ID_A, 1000);
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&fresh).await.unwrap();
	let mut stored = tx
		.clients()
		.get(&ClientId::parse(ID_A).unwrap())
		.await
		.unwrap()
		.unwrap();
	assert!(stored.pull_events().is_empty());

	let mut issued = token(7);
	tx.initial_access_tokens().insert(&issued).await.unwrap();
	let mut stored = tx
		.initial_access_tokens()
		.get(&iat_id())
		.await
		.unwrap()
		.unwrap();
	assert!(stored.pull_events().is_empty());
	assert_eq!(issued.pull_events().len(), 1, "el original no se toca");
}

// FR-087 / FR-091 / D-17: la auditoría se devuelve ordenada por instante
#[tokio::test]
async fn fr091_audit_events_are_listed_ordered_by_instant() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.audit()
		.append(audit_event(30, AuditEventType::ClientPromoted))
		.await
		.unwrap();
	tx.audit()
		.append(audit_event(10, AuditEventType::ClientRegistered))
		.await
		.unwrap();
	tx.audit()
		.append(audit_event(20, AuditEventType::ClientSuspended))
		.await
		.unwrap();
	tx.audit()
		.append(audit_event(20, AuditEventType::ClientReactivated))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let types: Vec<String> = store
		.list_audit_events()
		.await
		.unwrap()
		.into_iter()
		.map(|view| view.event_type)
		.collect();
	assert_eq!(
		types,
		[
			"client_registered",
			"client_suspended",
			"client_reactivated",
			"client_promoted"
		]
	);
}

// NFR-005: la auditoría es append-only; los eventos confirmados se conservan
#[tokio::test]
async fn nfr005_committed_audit_events_are_kept_when_more_are_appended_later() {
	let store = InMemoryStore::new();
	for (at, event_type) in [
		(1, AuditEventType::ClientRegistered),
		(2, AuditEventType::ClientSuspended),
	] {
		let mut tx = store.begin().await.unwrap();
		tx.audit()
			.append(audit_event(at, event_type))
			.await
			.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(store.list_audit_events().await.unwrap().len(), at as usize);
	}
	// Una transacción descartada no borra nada de lo confirmado.
	{
		let mut tx = store.begin().await.unwrap();
		tx.audit()
			.append(audit_event(3, AuditEventType::ClientRevoked))
			.await
			.unwrap();
	}
	assert_eq!(store.list_audit_events().await.unwrap().len(), 2);
}

// FR-053 / FR-054 / BR-005: el registro de intentos cuenta por IP, y junto
// con el servicio de dominio rechaza el sexto registro de una hora
#[tokio::test]
async fn fr053_fr054_br005_attempts_are_counted_per_ip_and_feed_the_rate_limit() {
	let store = InMemoryStore::new();
	let busy = ip("203.0.113.10");
	let other = ip("198.51.100.7");
	let mut tx = store.begin().await.unwrap();
	for minute in [0, 10, 20, 30, 40] {
		tx.registration_attempts()
			.record_completed(busy, ts(minute * 60))
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();

	let limit = RegistrationRateLimit::default();
	let now = ts(45 * 60);
	let since = now.plus_secs(-limit.window_secs());
	let mut tx = store.begin().await.unwrap();
	let completed = tx
		.registration_attempts()
		.completed_since(busy, since)
		.await
		.unwrap();
	assert_eq!(completed.len(), 5);
	assert!(matches!(
		limit.check(&completed, now),
		Err(DomainError::RateLimited {
			retry_after_secs: 900
		})
	));

	let others = tx
		.registration_attempts()
		.completed_since(other, since)
		.await
		.unwrap();
	assert!(
		limit.check(&others, now).is_ok(),
		"otra IP no se ve afectada"
	);

	// 11:05: los de 10:00 ya no cuentan (y completed_since los excluye).
	let later = ts(65 * 60);
	let completed = tx
		.registration_attempts()
		.completed_since(busy, later.plus_secs(-limit.window_secs()))
		.await
		.unwrap();
	assert_eq!(completed.len(), 4);
	assert!(limit.check(&completed, later).is_ok());
}

#[tokio::test]
async fn attempts_recorded_in_a_transaction_are_visible_to_it_before_commit() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	let address = ip("203.0.113.10");
	tx.registration_attempts()
		.record_completed(address, ts(10))
		.await
		.unwrap();
	assert_eq!(
		tx.registration_attempts()
			.completed_since(address, ts(0))
			.await
			.unwrap(),
		vec![ts(10)]
	);
}

// FR-073: lista ordenada por fecha de registro
#[tokio::test]
async fn fr073_list_clients_returns_summaries_ordered_by_registration_date() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.clients().insert(&client(ID_B, 2000)).await.unwrap();
	tx.clients().insert(&client(ID_A, 1000)).await.unwrap();
	tx.commit().await.unwrap();

	let listed = store.list_clients().await.unwrap();
	let ids: Vec<&str> = listed.iter().map(|s| s.client_id.as_str()).collect();
	assert_eq!(ids, [ID_A, ID_B]);
	assert_eq!(listed[0].registered_at, ts(1000));
}

// FR-074 / NFR-002: el detalle existe para un cliente y no para otro
#[tokio::test]
async fn fr074_get_client_returns_the_detail_or_none() {
	let store = store_with_client(ID_A).await;
	let found = store
		.get_client(&ClientId::parse(ID_A).unwrap())
		.await
		.unwrap()
		.expect("existe");
	assert_eq!(found.client_id.as_str(), ID_A);
	assert_eq!(found.status, ClientStatus::Active);
	assert!(
		store
			.get_client(&ClientId::parse(ID_B).unwrap())
			.await
			.unwrap()
			.is_none()
	);
}

// Varias transacciones sucesivas desde hilos distintos no se pierden datos
#[tokio::test(flavor = "multi_thread")]
async fn sequential_transactions_from_several_threads_keep_every_commit() {
	let store = InMemoryStore::new();
	let ids = Mutex::new(Vec::new());
	let handle = tokio::runtime::Handle::current();
	thread::scope(|scope| {
		for n in 0..6 {
			let (store, ids) = (&store, &ids);
			let handle = &handle;
			scope.spawn(move || {
				handle.block_on(async {
					let id = format!("{n:b>32}");
					let mut tx = store.begin().await.unwrap();
					tx.clients().insert(&client(&id, 1000 + n)).await.unwrap();
					tx.commit().await.unwrap();
					ids.lock().unwrap().push(id);
				})
			});
		}
	});
	assert_eq!(store.list_clients().await.unwrap().len(), 6);
}
