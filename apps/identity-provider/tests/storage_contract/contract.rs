//! Suite de contrato de los puertos de almacenamiento (T6).
//!
//! Cada función recibe el `UnitOfWork` y las `ClientQueries` de un
//! almacenamiento **vacío y aislado**, y comprueba el comportamiento que
//! define el contrato de los puertos. La misma suite corre contra el
//! adaptador en memoria (referencia de comportamiento) y, con
//! `TEST_DATABASE_URL`, contra PostgreSQL.

use std::net::IpAddr;
use std::sync::mpsc;
use std::sync::{Barrier, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use identity_provider::client_registry::application::ports::{RegistrationAttemptLog, UnitOfWork};
use identity_provider::client_registry::application::queries::{
	ClientDetail, ClientQueries, ClientSummary,
};
use identity_provider::client_registry::domain::{
	Actor, AuditEventType, AuditSubject, ClientStatus, RegistrationRateLimit,
};
use identity_provider::shared_kernel::DomainError;

use super::support::{
	CLIENT_A, CLIENT_B, CLIENT_C, audit_event, client, client_id, public_native_draft, rich_draft,
	simple_client, token, token_hash, token_id, ts, web_draft,
};

const NOW: i64 = 1_795_428_000;

fn ip(raw: &str) -> IpAddr {
	raw.parse().expect("IP de prueba")
}

// ---- Ida y vuelta ----------------------------------------------------------

/// El agregado `Client` vuelve igual a como se guardó, en cada forma de
/// metadatos, y sin eventos pendientes (D-30, D-36).
pub async fn client_round_trips(uow: &dyn UnitOfWork, _queries: &dyn ClientQueries) {
	let originals = [
		simple_client(CLIENT_A, 1000),
		client(CLIENT_B, 1001, public_native_draft(), 2),
		client(CLIENT_C, 1002, rich_draft(), 3),
	];
	let mut tx = uow.begin().await.unwrap();
	for original in &originals {
		tx.clients().insert(original).await.unwrap();
	}
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	for original in &originals {
		let mut stored = tx
			.clients()
			.get(original.id())
			.await
			.unwrap()
			.expect("el cliente se guardó");
		assert_eq!(stored.snapshot(), original.snapshot());
		assert!(stored.pull_events().is_empty(), "sin eventos pendientes");
	}
}

/// Un cliente que cambió de estado, de nivel y de secreto se guarda con
/// `save` y vuelve igual; el revocado conserva su fila (BR-010).
pub async fn client_state_changes_are_saved(uow: &dyn UnitOfWork, _queries: &dyn ClientQueries) {
	let mut original = simple_client(CLIENT_A, 1000);
	let mut tx = uow.begin().await.unwrap();
	tx.clients().insert(&original).await.unwrap();
	tx.commit().await.unwrap();

	original
		.rotate_secret(identity_provider_secret(9), ts(2000), Actor::Administrator)
		.unwrap();
	original.suspend(ts(2100), Actor::Administrator).unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.clients().save(&original).await.unwrap();
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	let stored = tx.clients().get(original.id()).await.unwrap().unwrap();
	assert_eq!(stored.snapshot(), original.snapshot());
	assert_eq!(stored.status(), ClientStatus::Suspended);
	drop(tx);

	original.reactivate(ts(2200), Actor::Administrator).unwrap();
	original.revoke(ts(2300), Actor::Administrator).unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.clients().save(&original).await.unwrap();
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	let stored = tx.clients().get(original.id()).await.unwrap().unwrap();
	assert_eq!(stored.snapshot(), original.snapshot());
	assert!(stored.status().is_terminal());
	assert!(stored.registration_token_hash().is_none());
}

fn identity_provider_secret(
	seed: u8,
) -> identity_provider::client_registry::domain::ClientSecretHash {
	super::support::secret_hash(seed)
}

/// El initial access token vuelve igual: nuevo, usado y revocado.
pub async fn initial_access_token_round_trips(uow: &dyn UnitOfWork, _queries: &dyn ClientQueries) {
	let fresh = token("iat-fresh", 1, NOW);
	let mut used = token("iat-used", 2, NOW);
	used.consume(ts(NOW + 10)).unwrap();
	let mut revoked = token("iat-revoked", 3, NOW);
	revoked.revoke(ts(NOW + 20), Actor::Administrator).unwrap();

	let mut tx = uow.begin().await.unwrap();
	for original in [&fresh, &used, &revoked] {
		tx.initial_access_tokens().insert(original).await.unwrap();
	}
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	for (original, seed) in [(&fresh, 1), (&used, 2), (&revoked, 3)] {
		let by_id = tx
			.initial_access_tokens()
			.get(original.id())
			.await
			.unwrap()
			.expect("por id");
		let by_hash = tx
			.initial_access_tokens()
			.find_by_hash(&token_hash(seed))
			.await
			.unwrap()
			.expect("por hash");
		assert_eq!(by_id.snapshot(), original.snapshot());
		assert_eq!(by_hash.snapshot(), original.snapshot());
	}
	assert!(
		tx.initial_access_tokens()
			.find_by_hash(&token_hash(99))
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.initial_access_tokens()
			.get(&token_id("iat-desconocido"))
			.await
			.unwrap()
			.is_none()
	);
}

/// `save` de un token consumido persiste el uso (FR-009).
pub async fn initial_access_token_consumption_is_saved(
	uow: &dyn UnitOfWork,
	_queries: &dyn ClientQueries,
) {
	let mut original = token("iat-save", 4, NOW);
	let mut tx = uow.begin().await.unwrap();
	tx.initial_access_tokens().insert(&original).await.unwrap();
	tx.commit().await.unwrap();

	original.consume(ts(NOW + 5)).unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.initial_access_tokens().save(&original).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let stored = tx
		.initial_access_tokens()
		.find_by_hash(&token_hash(4))
		.await
		.unwrap()
		.unwrap();
	assert_eq!(stored.used_at(), Some(ts(NOW + 5)));
	assert!(stored.clone().consume(ts(NOW + 6)).is_err());
}

// ---- Duplicados y ausentes -------------------------------------------------

/// BR-010: insertar un `client_id` existente es `Conflict`, también si está
/// revocado; el conflicto no deja la transacción inservible.
pub async fn duplicate_client_insert_is_a_conflict(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut original = simple_client(CLIENT_A, 1000);
	let mut tx = uow.begin().await.unwrap();
	tx.clients().insert(&original).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(matches!(
		tx.clients().insert(&original).await,
		Err(DomainError::Conflict { .. })
	));
	// la transacción sigue sirviendo: se puede escribir otro cliente y confirmar
	tx.clients()
		.insert(&simple_client(CLIENT_B, 1001))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(queries.list_clients().await.unwrap().len(), 2);

	// revocado sigue ocupando el id
	original.revoke(ts(2000), Actor::Administrator).unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.clients().save(&original).await.unwrap();
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	assert!(matches!(
		tx.clients().insert(&simple_client(CLIENT_A, 3000)).await,
		Err(DomainError::Conflict { .. })
	));
}

/// Dentro de una misma transacción, dos inserciones del mismo id también
/// chocan.
pub async fn duplicate_client_insert_within_one_transaction_is_a_conflict(
	uow: &dyn UnitOfWork,
	_queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	tx.clients()
		.insert(&simple_client(CLIENT_A, 1000))
		.await
		.unwrap();
	assert!(matches!(
		tx.clients().insert(&simple_client(CLIENT_A, 1001)).await,
		Err(DomainError::Conflict { .. })
	));
}

/// D-33: el id o el hash repetidos del initial access token son `Conflict`.
pub async fn duplicate_initial_access_token_insert_is_a_conflict(
	uow: &dyn UnitOfWork,
	_queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	tx.initial_access_tokens()
		.insert(&token("iat-one", 5, NOW))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(matches!(
		tx.initial_access_tokens()
			.insert(&token("iat-one", 6, NOW))
			.await,
		Err(DomainError::Conflict { .. })
	));
	assert!(matches!(
		tx.initial_access_tokens()
			.insert(&token("iat-two", 5, NOW))
			.await,
		Err(DomainError::Conflict { .. })
	));
	// ninguno de los dos intentos dejó nada, y la transacción sigue sirviendo
	tx.initial_access_tokens()
		.insert(&token("iat-two", 7, NOW))
		.await
		.unwrap();
	tx.commit().await.unwrap();
}

pub async fn save_of_unknown_aggregates_is_not_found(uow: &dyn UnitOfWork, _q: &dyn ClientQueries) {
	let mut tx = uow.begin().await.unwrap();
	assert!(matches!(
		tx.clients().save(&simple_client(CLIENT_A, 1000)).await,
		Err(DomainError::NotFound { .. })
	));
	assert!(matches!(
		tx.initial_access_tokens()
			.save(&token("iat-x", 1, NOW))
			.await,
		Err(DomainError::NotFound { .. })
	));
	assert!(
		tx.clients()
			.get(&client_id(CLIENT_A))
			.await
			.unwrap()
			.is_none()
	);
}

// ---- Transacciones ---------------------------------------------------------

async fn write_everything(
	tx: &mut dyn identity_provider::client_registry::application::ports::Transaction,
) {
	let mut token = token("iat-tx", 8, NOW);
	token.consume(ts(NOW + 1)).unwrap();
	tx.clients()
		.insert(&simple_client(CLIENT_A, NOW))
		.await
		.unwrap();
	tx.initial_access_tokens().insert(&token).await.unwrap();
	tx.audit()
		.append(audit_event(
			AuditEventType::ClientRegistered,
			NOW,
			Actor::Integrator,
			AuditSubject::Client(client_id(CLIENT_A)),
		))
		.await
		.unwrap();
	tx.registration_attempts()
		.record_completed(ip("203.0.113.10"), ts(NOW))
		.await
		.unwrap();
}

/// Soltar la transacción sin `commit` descarta todo y libera los bloqueos.
pub async fn dropping_a_transaction_rolls_everything_back(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	write_everything(tx.as_mut()).await;
	drop(tx);

	assert!(queries.list_clients().await.unwrap().is_empty());
	assert!(queries.list_audit_events().await.unwrap().is_empty());
	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.clients()
			.get(&client_id(CLIENT_A))
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.initial_access_tokens()
			.find_by_hash(&token_hash(8))
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.registration_attempts()
			.completed_since(ip("203.0.113.10"), ts(0))
			.await
			.unwrap()
			.is_empty()
	);
	// el descarte liberó los bloqueos: el mismo id se puede volver a escribir
	write_everything(tx.as_mut()).await;
	tx.commit().await.unwrap();
	assert_eq!(queries.list_clients().await.unwrap().len(), 1);
}

/// FR-001, FR-009: cliente, token consumido, auditoría e intento se
/// confirman juntos; antes del `commit` las consultas no ven nada.
pub async fn commit_is_atomic_across_all_four_ports(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	write_everything(tx.as_mut()).await;
	assert!(
		queries.list_clients().await.unwrap().is_empty(),
		"las consultas leen solo lo confirmado"
	);
	assert!(queries.list_audit_events().await.unwrap().is_empty());
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.clients()
			.get(&client_id(CLIENT_A))
			.await
			.unwrap()
			.is_some()
	);
	let stored = tx
		.initial_access_tokens()
		.find_by_hash(&token_hash(8))
		.await
		.unwrap()
		.unwrap();
	assert_eq!(stored.used_at(), Some(ts(NOW + 1)));
	assert_eq!(
		tx.registration_attempts()
			.completed_since(ip("203.0.113.10"), ts(0))
			.await
			.unwrap(),
		vec![ts(NOW)]
	);
	drop(tx);
	assert_eq!(queries.list_clients().await.unwrap().len(), 1);
	assert_eq!(queries.list_audit_events().await.unwrap().len(), 1);
}

// ---- Concurrencia ----------------------------------------------------------

/// FR-009, FR-010, D-37: de dos registros simultáneos con el mismo initial
/// access token solo uno lo consume; el otro ve el token usado.
pub async fn an_initial_access_token_is_consumed_only_once_under_two_threads(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	const ROUNDS: u8 = 8;
	for round in 0..ROUNDS {
		let seed = 20 + round;
		let id = format!("iat-race-{round}");
		let mut tx = uow.begin().await.unwrap();
		tx.initial_access_tokens()
			.insert(&token(&id, seed, NOW))
			.await
			.unwrap();
		tx.commit().await.unwrap();

		let barrier = Barrier::new(2);
		let handle = tokio::runtime::Handle::current();
		let wins: Vec<bool> = thread::scope(|scope| {
			let handles: Vec<_> = (0..2)
				.map(|_| {
					scope.spawn(|| {
						handle.block_on(async {
							barrier.wait();
							let mut tx = uow.begin().await.unwrap();
							let mut token = tx
								.initial_access_tokens()
								.find_by_hash(&token_hash(seed))
								.await
								.unwrap()
								.expect("el token existe");
							match token.consume(ts(NOW + 1)) {
								Ok(()) => {
									tx.initial_access_tokens().save(&token).await.unwrap();
									tx.audit()
										.append(audit_event(
											AuditEventType::InitialAccessTokenUsed,
											NOW + 1,
											Actor::Integrator,
											AuditSubject::InitialAccessToken(token_id(&id)),
										))
										.await
										.unwrap();
									tx.commit().await.unwrap();
									true
								}
								Err(DomainError::Unauthenticated { .. }) => false,
								Err(other) => panic!("error inesperado: {other:?}"),
							}
						})
					})
				})
				.collect();
			handles
				.into_iter()
				.map(|handle| handle.join().expect("hilo sin pánico"))
				.collect()
		});
		assert_eq!(
			wins.iter().filter(|won| **won).count(),
			1,
			"ronda {round}: exactamente un ganador, resultados {wins:?}"
		);
	}
	let used = queries
		.list_audit_events()
		.await
		.unwrap()
		.into_iter()
		.filter(|event| event.event_type == "initial_access_token_used")
		.count();
	assert_eq!(used, usize::from(ROUNDS), "un uso auditado por ronda");
}

/// Sección 13: si el administrador y el cliente mutan a la vez el mismo
/// cliente, gana el primero y el segundo ve su resultado.
pub async fn concurrent_mutations_of_one_client_serialize(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	tx.clients()
		.insert(&simple_client(CLIENT_A, 1000))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let barrier = Barrier::new(2);
	let handle = tokio::runtime::Handle::current();
	let wins: Vec<bool> = thread::scope(|scope| {
		let handles: Vec<_> = (0..2)
			.map(|_| {
				scope.spawn(|| {
					handle.block_on(async {
						barrier.wait();
						let mut tx = uow.begin().await.unwrap();
						let mut client = tx
							.clients()
							.get(&client_id(CLIENT_A))
							.await
							.unwrap()
							.expect("existe");
						match client.suspend(ts(NOW), Actor::Administrator) {
							Ok(()) => {
								tx.clients().save(&client).await.unwrap();
								tx.commit().await.unwrap();
								true
							}
							Err(DomainError::Conflict { .. }) => false,
							Err(other) => panic!("error inesperado: {other:?}"),
						}
					})
				})
			})
			.collect();
		handles
			.into_iter()
			.map(|handle| handle.join().expect("hilo sin pánico"))
			.collect()
	});
	assert_eq!(wins.iter().filter(|won| **won).count(), 1, "{wins:?}");
	let detail = queries
		.get_client(&client_id(CLIENT_A))
		.await
		.unwrap()
		.expect("existe");
	assert_eq!(detail.status, ClientStatus::Suspended);
}

/// BR-005, FR-053: con 8 registros simultáneos desde la misma IP solo 5
/// caben en la hora; contar y anotar no tiene carreras.
pub async fn the_rate_limit_holds_under_concurrency(uow: &dyn UnitOfWork, _q: &dyn ClientQueries) {
	let limit = RegistrationRateLimit::default();
	let address = ip("203.0.113.77");
	let now = ts(NOW);
	let barrier = Barrier::new(8);
	let handle = tokio::runtime::Handle::current();
	let accepted: Vec<bool> = thread::scope(|scope| {
		let handles: Vec<_> = (0..8)
			.map(|_| {
				scope.spawn(|| {
					handle.block_on(async {
						barrier.wait();
						let mut tx = uow.begin().await.unwrap();
						let since = now.plus_secs(-limit.window_secs());
						let completed = tx
							.registration_attempts()
							.completed_since(address, since)
							.await
							.unwrap();
						match limit.check(&completed, now) {
							Ok(()) => {
								tx.registration_attempts()
									.record_completed(address, now)
									.await
									.unwrap();
								tx.commit().await.unwrap();
								true
							}
							Err(DomainError::RateLimited { .. }) => false,
							Err(other) => panic!("error inesperado: {other:?}"),
						}
					})
				})
			})
			.collect();
		handles
			.into_iter()
			.map(|handle| handle.join().expect("hilo sin pánico"))
			.collect()
	});
	assert_eq!(accepted.iter().filter(|ok| **ok).count(), 5, "{accepted:?}");
	let mut tx = uow.begin().await.unwrap();
	assert_eq!(
		tx.registration_attempts()
			.completed_since(address, ts(0))
			.await
			.unwrap()
			.len(),
		5
	);
}

/// Las consultas leen lo confirmado sin esperar a una transacción que tiene
/// filas bloqueadas y cambios sin confirmar.
pub async fn queries_do_not_wait_for_open_writers(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	tx.clients()
		.insert(&simple_client(CLIENT_A, 1000))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut writer = uow.begin().await.unwrap();
	let mut client = writer
		.clients()
		.get(&client_id(CLIENT_A))
		.await
		.unwrap()
		.unwrap();
	client.suspend(ts(NOW), Actor::Administrator).unwrap();
	writer.clients().save(&client).await.unwrap();

	let (sender, receiver) = mpsc::channel();
	let handle = tokio::runtime::Handle::current();
	let outcome = thread::scope(|scope| {
		scope.spawn(|| {
			handle.block_on(async {
				let listed = queries.list_clients().await;
				let detail = queries.get_client(&client_id(CLIENT_A)).await;
				let audit = queries.list_audit_events().await;
				let _ = sender.send((listed, detail, audit));
			})
		});
		receiver.recv_timeout(Duration::from_secs(10))
	});
	let (listed, detail, audit) = outcome.expect("las consultas no deben esperar al escritor");
	assert_eq!(listed.unwrap().len(), 1);
	assert_eq!(
		detail.unwrap().unwrap().status,
		ClientStatus::Active,
		"se ve el estado confirmado, no el pendiente"
	);
	assert!(audit.unwrap().is_empty());
	drop(writer);
}

// ---- Registros por IP ------------------------------------------------------

/// BR-005: `completed_since` es por IP e inclusivo en el instante inicial; el
/// sexto registro de una IP en la hora es `RateLimited`.
pub async fn registration_attempts_are_counted_per_ip_and_since_an_instant(
	uow: &dyn UnitOfWork,
	_queries: &dyn ClientQueries,
) {
	let a = ip("203.0.113.10");
	let b = ip("198.51.100.7");
	let v6 = ip("2001:db8::1");
	let mut tx = uow.begin().await.unwrap();
	for (address, at) in [(a, 100), (a, 200), (a, 300), (b, 150), (v6, 250)] {
		tx.registration_attempts()
			.record_completed(address, ts(at))
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let log = tx.registration_attempts();
	// el puerto no fija el orden de los instantes
	let since = async |log: &dyn RegistrationAttemptLog, address: IpAddr, at: i64| {
		let mut found = log.completed_since(address, ts(at)).await.unwrap();
		found.sort();
		found
	};
	assert_eq!(
		since(&*log, a, 200).await,
		vec![ts(200), ts(300)],
		"inclusivo en el instante inicial"
	);
	assert_eq!(since(&*log, a, 301).await, vec![]);
	assert_eq!(since(&*log, b, 0).await, vec![ts(150)]);
	assert_eq!(since(&*log, v6, 0).await, vec![ts(250)]);
	assert!(since(&*log, ip("192.0.2.1"), 0).await.is_empty());
	// lo anotado en la propia transacción cuenta aunque no se haya confirmado
	log.record_completed(b, ts(400)).await.unwrap();
	assert_eq!(since(&*log, b, 0).await, vec![ts(150), ts(400)]);
	drop(tx);
	let mut tx = uow.begin().await.unwrap();
	assert_eq!(
		since(tx.registration_attempts(), b, 0).await,
		vec![ts(150)],
		"lo no confirmado se descartó"
	);
}

/// BR-005 con el servicio de dominio: cinco por hora, el sexto se rechaza
/// con `Retry-After`, y vuelve a caber cuando el más antiguo sale de la
/// ventana.
pub async fn the_sixth_registration_in_an_hour_is_rate_limited(
	uow: &dyn UnitOfWork,
	_queries: &dyn ClientQueries,
) {
	let limit = RegistrationRateLimit::default();
	let address = ip("203.0.113.10");
	let mut tx = uow.begin().await.unwrap();
	for minute in 0..5 {
		tx.registration_attempts()
			.record_completed(address, ts(NOW + minute * 60))
			.await
			.unwrap();
	}
	tx.commit().await.unwrap();

	let check_at = async |at: i64| {
		let mut tx = uow.begin().await.unwrap();
		let now = ts(at);
		let completed = tx
			.registration_attempts()
			.completed_since(address, now.plus_secs(-limit.window_secs()))
			.await
			.unwrap();
		limit.check(&completed, now)
	};
	assert!(matches!(
		check_at(NOW + 300).await,
		Err(DomainError::RateLimited { .. })
	));
	// el primero (NOW) sale de la ventana a las NOW + 3600
	assert!(check_at(NOW + 3600).await.is_ok());
}

// ---- Auditoría y consultas -------------------------------------------------

/// FR-089, D-17, NFR-005: la auditoría se lista ordenada por instante (a
/// igual instante, por inserción) y solo con lo confirmado.
pub async fn audit_events_are_listed_by_instant_then_insertion(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let subject = |raw: &str| AuditSubject::Client(client_id(raw));
	let events = [
		audit_event(
			AuditEventType::ClientSuspended,
			300,
			Actor::Administrator,
			subject(CLIENT_A),
		),
		audit_event(
			AuditEventType::ClientRegistered,
			100,
			Actor::Integrator,
			subject(CLIENT_A),
		),
		audit_event(
			AuditEventType::ClientMetadataUpdated,
			200,
			Actor::Client(client_id(CLIENT_A)),
			subject(CLIENT_A),
		),
		audit_event(
			AuditEventType::InitialAccessTokenIssued,
			100,
			Actor::Administrator,
			AuditSubject::InitialAccessToken(token_id("iat-audit")),
		),
	];
	// en dos transacciones, y una tercera descartada
	let mut tx = uow.begin().await.unwrap();
	tx.audit().append(events[0].clone()).await.unwrap();
	tx.audit().append(events[1].clone()).await.unwrap();
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.audit().append(events[2].clone()).await.unwrap();
	tx.audit().append(events[3].clone()).await.unwrap();
	tx.commit().await.unwrap();
	let mut discarded = uow.begin().await.unwrap();
	discarded
		.audit()
		.append(audit_event(
			AuditEventType::ClientRevoked,
			50,
			Actor::Administrator,
			subject(CLIENT_A),
		))
		.await
		.unwrap();
	drop(discarded);

	let listed = queries.list_audit_events().await.unwrap();
	let summary: Vec<(&str, i64)> = listed
		.iter()
		.map(|event| (event.event_type.as_str(), event.occurred_at.epoch_secs()))
		.collect();
	assert_eq!(
		summary,
		[
			("client_registered", 100),
			("initial_access_token_issued", 100),
			("client_metadata_updated", 200),
			("client_suspended", 300),
		]
	);
	assert_eq!(listed[0].actor_kind, "integrator");
	assert_eq!(listed[0].actor_client_id, None);
	assert_eq!(listed[0].subject_kind, "client");
	assert_eq!(listed[0].subject_id, CLIENT_A);
	assert_eq!(listed[1].subject_kind, "initial_access_token");
	assert_eq!(listed[1].subject_id, "iat-audit");
	assert_eq!(listed[2].actor_kind, "client");
	assert_eq!(listed[2].actor_client_id.as_deref(), Some(CLIENT_A));
}

/// FR-073, FR-074, BR-010: la lista va ordenada por alta y luego por
/// `client_id` (orden de bytes), incluye revocados y el detalle coincide con
/// el agregado.
pub async fn client_queries_list_and_detail(uow: &dyn UnitOfWork, queries: &dyn ClientQueries) {
	let named = client(CLIENT_C, 1000, rich_draft(), 3);
	let mut revoked = simple_client(CLIENT_B, 1000);
	revoked.revoke(ts(2000), Actor::Administrator).unwrap();
	// mismo instante que los otros dos: el desempate es el client_id
	let first = simple_client(CLIENT_A, 1000);
	let later = client("z9y8x7w6v5u4t3s2r1q0p9o8n7m6l5k4j3", 3000, web_draft(), 4);

	let mut tx = uow.begin().await.unwrap();
	for client in [&named, &revoked, &first, &later] {
		tx.clients().insert(client).await.unwrap();
	}
	tx.commit().await.unwrap();

	let listed = queries.list_clients().await.unwrap();
	let order: Vec<&str> = listed.iter().map(|c| c.client_id.as_str()).collect();
	// A igual instante (1000) manda el orden de bytes del client_id: «Aa…»
	// (mayúscula) < «aa…» < «c3…»; con la intercalación del idioma «aa…» iría
	// antes que «Aa…», así que esto comprueba que no se usa.
	assert_eq!(
		order,
		[
			CLIENT_A,
			CLIENT_B,
			CLIENT_C,
			"z9y8x7w6v5u4t3s2r1q0p9o8n7m6l5k4j3"
		]
	);
	assert_eq!(listed[0], ClientSummary::from_client(&first));
	assert_eq!(listed[1], ClientSummary::from_client(&revoked));
	assert_eq!(listed[1].status, ClientStatus::Revoked);
	assert_eq!(listed[2], ClientSummary::from_client(&named));
	assert_eq!(listed[2].client_name.as_deref(), Some("Panel de flota"));
	assert_eq!(listed[0].client_name, None);

	let detail = queries
		.get_client(&client_id(CLIENT_C))
		.await
		.unwrap()
		.unwrap();
	assert_eq!(detail, ClientDetail::from_client(&named));
	assert!(
		queries
			.get_client(&client_id("q0w1e2r3t4y5u6i7o8p9a0s1d2f3g4h5j6"))
			.await
			.unwrap()
			.is_none()
	);
	// el cliente revocado se conserva y se consulta
	let revoked_detail = queries
		.get_client(&client_id(CLIENT_B))
		.await
		.unwrap()
		.unwrap();
	assert_eq!(revoked_detail.status, ClientStatus::Revoked);
}

/// Las consultas son seguras para varios hilos a la vez.
pub async fn queries_are_safe_to_share_between_threads(
	uow: &dyn UnitOfWork,
	queries: &dyn ClientQueries,
) {
	let mut tx = uow.begin().await.unwrap();
	tx.clients()
		.insert(&simple_client(CLIENT_A, 1000))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let failures = Mutex::new(0_usize);
	let handle = tokio::runtime::Handle::current();
	thread::scope(|scope| {
		for _ in 0..4 {
			scope.spawn(|| {
				handle.block_on(async {
					for _ in 0..5 {
						let ok = queries
							.list_clients()
							.await
							.is_ok_and(|list| list.len() == 1)
							&& queries
								.get_client(&client_id(CLIENT_A))
								.await
								.is_ok_and(|detail| detail.is_some());
						if !ok {
							*failures.lock().unwrap_or_else(PoisonError::into_inner) += 1;
						}
					}
				})
			});
		}
	});
	assert_eq!(*failures.lock().unwrap_or_else(PoisonError::into_inner), 0);
}
