//! Pruebas de contrato de los puertos de almacenamiento de `key-management`.
//! Solo conocen `&dyn UnitOfWork` y `&dyn KeyQueries`: el mismo cuerpo corre
//! contra memoria y contra PostgreSQL.

use std::time::Duration;

use identity_provider::key_management::application::KeyQueries;
use identity_provider::key_management::application::ports::{KeyMaterialQueries, UnitOfWork};
use identity_provider::key_management::domain::{
	Actor, AdministratorId, Algorithm, AuditEvent, AuditEventType, KeyStatus,
};
use identity_provider::shared_kernel::DomainError;

use super::support::{active, encrypted, next, store, ts};

fn is_conflict(result: &Result<(), DomainError>) -> bool {
	matches!(result, Err(DomainError::Conflict { .. }))
}

// FR-037 / FR-032: la clave y su auditoría se guardan juntas y vuelven iguales
pub async fn key_and_audit_round_trip(uow: &dyn UnitOfWork, queries: &dyn KeyQueries) {
	let key = active(Algorithm::Es256, 1, 100);
	store(uow, &key).await;

	let views = queries.list_keys().await.unwrap();
	assert_eq!(views.len(), 1);
	let view = &views[0];
	assert_eq!(&view.kid, key.kid());
	assert_eq!(view.algorithm, Algorithm::Es256);
	assert_eq!(view.status, KeyStatus::Active);
	assert_eq!(view.public_jwk, *key.public_jwk());
	assert_eq!(view.generated_at, ts(100));
	assert_eq!(view.activated_at, Some(ts(100)));
	assert_eq!(view.retired_at, None);

	let events = queries.list_audit_events().await.unwrap();
	assert_eq!(events.len(), 2);
	assert_eq!(events[0].event_type(), AuditEventType::Generation);
	assert_eq!(events[1].event_type(), AuditEventType::Activation);
	assert_eq!(events[0].kid(), key.kid());
	assert_eq!(events[0].actor(), &Actor::RotationScheduler);

	// el texto cifrado vuelve idéntico (solo para la comprobación de la clave maestra)
	let (kid, material) = queries.private_material_sample().await.unwrap().unwrap();
	assert_eq!(&kid, key.kid());
	assert_eq!(Some(&material), key.private_key());
}

// SPEC §11: las transiciones se guardan y el material se destruye
pub async fn state_changes_are_saved_and_destroy_the_material(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let original = active(Algorithm::EdDsa, 2, 100);
	store(uow, &original).await;

	let mut tx = uow.begin().await.unwrap();
	let mut key = tx
		.keys()
		.get(original.kid())
		.await
		.unwrap()
		.expect("existe");
	key.retire(ts(200), Actor::RotationScheduler).unwrap();
	tx.keys().save(&key).await.unwrap();
	tx.commit().await.unwrap();
	let view = queries.list_keys().await.unwrap().remove(0);
	assert_eq!(view.status, KeyStatus::Retired);
	assert_eq!(view.retired_at, Some(ts(200)));
	assert!(queries.private_material_sample().await.unwrap().is_some());

	let mut tx = uow.begin().await.unwrap();
	let mut key = tx.keys().get(original.kid()).await.unwrap().unwrap();
	key.expire(ts(300), Actor::RotationScheduler).unwrap();
	tx.keys().save(&key).await.unwrap();
	tx.commit().await.unwrap();
	let view = queries.list_keys().await.unwrap().remove(0);
	assert_eq!(view.status, KeyStatus::Expired);
	assert_eq!(view.expired_at, Some(ts(300)));
	// BR-010: sin material privado, pero la parte pública se conserva
	assert!(queries.private_material_sample().await.unwrap().is_none());
	assert_eq!(view.public_jwk, *original.public_jwk());
}

// FR-005: el kid es único
pub async fn a_duplicate_kid_is_a_conflict(uow: &dyn UnitOfWork, _queries: &dyn KeyQueries) {
	let key = active(Algorithm::Es256, 3, 1);
	store(uow, &key).await;
	let mut tx = uow.begin().await.unwrap();
	// misma clave pública => mismo kid, aunque ya no pudiera ser activa
	let mut other = key.clone();
	other.retire(ts(2), Actor::RotationScheduler).unwrap();
	assert!(is_conflict(&tx.keys().insert(&other).await));
}

pub async fn a_duplicate_kid_within_one_transaction_is_a_conflict(
	uow: &dyn UnitOfWork,
	_queries: &dyn KeyQueries,
) {
	let key = next(Algorithm::Es256, 4, 1);
	let mut tx = uow.begin().await.unwrap();
	tx.keys().insert(&key).await.unwrap();
	assert!(is_conflict(&tx.keys().insert(&key).await));
}

// NFR-007: una activa y a lo sumo una siguiente por algoritmo
pub async fn only_one_active_and_one_next_per_algorithm(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	store(uow, &active(Algorithm::Rs256, 1, 10)).await;
	store(uow, &next(Algorithm::Rs256, 2, 10)).await;

	let mut tx = uow.begin().await.unwrap();
	assert!(is_conflict(
		&tx.keys().insert(&active(Algorithm::Rs256, 3, 11)).await
	));
	drop(tx);
	let mut tx = uow.begin().await.unwrap();
	assert!(is_conflict(
		&tx.keys().insert(&next(Algorithm::Rs256, 4, 11)).await
	));
	drop(tx);
	// otro algoritmo (aunque de la misma clase RSA) sí puede
	store(uow, &active(Algorithm::RsaOaep, 5, 11)).await;
	store(uow, &next(Algorithm::RsaOaep, 6, 11)).await;
	assert_eq!(queries.list_keys().await.unwrap().len(), 4);
}

// FR-007: la siguiente solo puede activarse cuando la activa deja de serlo
pub async fn activating_the_next_key_needs_the_active_one_retired_first(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let current = active(Algorithm::Es256, 1, 10);
	let upcoming = next(Algorithm::Es256, 2, 10);
	store(uow, &current).await;
	store(uow, &upcoming).await;

	// activar sin retirar la anterior rompería «una activa por algoritmo»
	let mut tx = uow.begin().await.unwrap();
	let mut key = tx.keys().get(upcoming.kid()).await.unwrap().unwrap();
	key.activate(ts(20), Actor::RotationScheduler).unwrap();
	assert!(is_conflict(&tx.keys().save(&key).await));
	drop(tx);

	// rotación normal: retirar la activa y activar la siguiente, juntas
	let mut tx = uow.begin().await.unwrap();
	let mut old = tx
		.keys()
		.find_active(Algorithm::Es256)
		.await
		.unwrap()
		.unwrap();
	let mut new = tx
		.keys()
		.find_next(Algorithm::Es256)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(old.kid(), current.kid());
	assert_eq!(new.kid(), upcoming.kid());
	old.retire(ts(20), Actor::RotationScheduler).unwrap();
	tx.keys().save(&old).await.unwrap();
	new.activate(ts(20), Actor::RotationScheduler).unwrap();
	tx.keys().save(&new).await.unwrap();
	tx.commit().await.unwrap();

	let views = queries.list_keys().await.unwrap();
	let status_of = |kid| views.iter().find(|v| &v.kid == kid).unwrap().status;
	assert_eq!(status_of(current.kid()), KeyStatus::Retired);
	assert_eq!(status_of(upcoming.kid()), KeyStatus::Active);
}

pub async fn find_active_and_find_next_return_the_key_of_that_algorithm(
	uow: &dyn UnitOfWork,
	_queries: &dyn KeyQueries,
) {
	let a = active(Algorithm::EdDsa, 1, 1);
	let n = next(Algorithm::EdDsa, 2, 1);
	store(uow, &a).await;
	store(uow, &n).await;
	let mut tx = uow.begin().await.unwrap();
	assert_eq!(
		tx.keys()
			.find_active(Algorithm::EdDsa)
			.await
			.unwrap()
			.unwrap()
			.kid(),
		a.kid()
	);
	assert_eq!(
		tx.keys()
			.find_next(Algorithm::EdDsa)
			.await
			.unwrap()
			.unwrap()
			.kid(),
		n.kid()
	);
	assert!(
		tx.keys()
			.find_active(Algorithm::Es256)
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.keys()
			.find_next(Algorithm::Es256)
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.keys()
			.get(active(Algorithm::Es256, 9, 1).kid())
			.await
			.unwrap()
			.is_none()
	);
}

pub async fn save_of_an_unknown_key_is_not_found(uow: &dyn UnitOfWork, _queries: &dyn KeyQueries) {
	let mut tx = uow.begin().await.unwrap();
	let result = tx.keys().save(&active(Algorithm::Es256, 7, 1)).await;
	assert!(matches!(result, Err(DomainError::NotFound { .. })));
}

// US-013: soltar la transacción descarta la clave y su auditoría
pub async fn dropping_a_transaction_rolls_back_key_and_audit(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let mut key = active(Algorithm::Es256, 5, 1);
	let mut tx = uow.begin().await.unwrap();
	tx.keys().insert(&key).await.unwrap();
	for event in key.pull_events() {
		tx.audit().append(AuditEvent::from(&event)).await.unwrap();
	}
	drop(tx);
	assert!(queries.list_keys().await.unwrap().is_empty());
	assert!(queries.list_audit_events().await.unwrap().is_empty());
	assert!(queries.private_material_sample().await.unwrap().is_none());
}

// NFR-007: dos instancias intentan activar a la vez una clave del mismo
// algoritmo: solo una gana y no quedan dos activas
pub async fn two_concurrent_active_inserts_leave_exactly_one(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	async fn attempt(uow: &dyn UnitOfWork, seed: u8) -> Result<(), DomainError> {
		let mut key = active(Algorithm::Es256, seed, 50);
		let mut tx = uow.begin().await?;
		tx.keys().insert(&key).await?;
		for event in key.pull_events() {
			tx.audit().append(AuditEvent::from(&event)).await?;
		}
		// mantiene la transacción abierta para que se solapen
		tokio::time::sleep(Duration::from_millis(150)).await;
		tx.commit().await
	}
	let (a, b) = tokio::join!(attempt(uow, 1), attempt(uow, 2));
	assert_eq!(
		[a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(),
		1,
		"{a:?} {b:?}"
	);
	assert!(is_conflict(&a) || is_conflict(&b));
	let views = queries.list_keys().await.unwrap();
	assert_eq!(views.len(), 1);
	assert_eq!(views[0].status, KeyStatus::Active);
	// la auditoría de quien perdió se descartó con su transacción
	assert_eq!(queries.list_audit_events().await.unwrap().len(), 2);
}

// ADR-002: FOR UPDATE al mutar: dos mutaciones de la misma clave se serializan
pub async fn concurrent_mutations_of_one_key_serialize(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let key = active(Algorithm::EdDsa, 1, 10);
	store(uow, &key).await;
	let kid = key.kid().clone();
	async fn retire(
		uow: &dyn UnitOfWork,
		kid: &identity_provider::key_management::domain::Kid,
		at: i64,
	) -> Result<(), DomainError> {
		let mut tx = uow.begin().await?;
		let mut key = tx.keys().get(kid).await?.expect("existe");
		tokio::time::sleep(Duration::from_millis(100)).await;
		key.retire(ts(at), Actor::RotationScheduler)?;
		tx.keys().save(&key).await?;
		tx.commit().await
	}
	let (a, b) = tokio::join!(retire(uow, &kid, 20), retire(uow, &kid, 21));
	// la segunda espera, ve «retirada» y su transición es un conflicto
	assert_eq!([a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(), 1);
	assert!(is_conflict(&a) || is_conflict(&b));
	assert_eq!(
		queries.list_keys().await.unwrap()[0].status,
		KeyStatus::Retired
	);
}

// ADR-002: las lecturas sin mutación no esperan a quien escribe
pub async fn queries_do_not_wait_for_open_writers(uow: &dyn UnitOfWork, queries: &dyn KeyQueries) {
	let key = active(Algorithm::Es256, 1, 10);
	store(uow, &key).await;
	let mut tx = uow.begin().await.unwrap();
	let _locked = tx.keys().get(key.kid()).await.unwrap().unwrap();
	let listed = tokio::time::timeout(Duration::from_secs(5), queries.list_keys())
		.await
		.expect("la consulta no debe esperar al escritor")
		.unwrap();
	assert_eq!(listed.len(), 1);
	let events = tokio::time::timeout(Duration::from_secs(5), queries.list_audit_events())
		.await
		.expect("la consulta no debe esperar al escritor");
	assert!(events.is_ok());
}

// FR-035: orden por instante y, a igual instante, por inserción; el actor
// administrador conserva su identificador
pub async fn audit_events_are_listed_by_instant_then_insertion(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let key = active(Algorithm::EdDsa, 1, 100);
	let admin = Actor::Administrator(AdministratorId::parse("admin-7").unwrap());
	let make = |kind, at, actor: &Actor| {
		AuditEvent::new(
			kind,
			key.kid().clone(),
			Algorithm::EdDsa,
			ts(at),
			actor.clone(),
		)
	};
	let mut tx = uow.begin().await.unwrap();
	tx.audit()
		.append(make(AuditEventType::Revocation, 300, &admin))
		.await
		.unwrap();
	tx.audit()
		.append(make(
			AuditEventType::RotationFailure,
			100,
			&Actor::RotationScheduler,
		))
		.await
		.unwrap();
	tx.audit()
		.append(make(
			AuditEventType::LimitDisable,
			100,
			&Actor::RotationScheduler,
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let events = queries.list_audit_events().await.unwrap();
	let kinds: Vec<_> = events.iter().map(AuditEvent::event_type).collect();
	assert_eq!(
		kinds,
		vec![
			AuditEventType::RotationFailure,
			AuditEventType::LimitDisable,
			AuditEventType::Revocation
		]
	);
	assert_eq!(events[2].actor(), &admin);
	assert_eq!(events[2].occurred_at(), ts(300));
}

// listado: de la más antigua a la más reciente
pub async fn keys_are_listed_oldest_first(uow: &dyn UnitOfWork, queries: &dyn KeyQueries) {
	store(uow, &active(Algorithm::EdDsa, 1, 300)).await;
	store(uow, &active(Algorithm::Es256, 2, 100)).await;
	store(uow, &active(Algorithm::Rs256, 3, 200)).await;
	let order: Vec<_> = queries
		.list_keys()
		.await
		.unwrap()
		.iter()
		.map(|v| v.algorithm)
		.collect();
	assert_eq!(
		order,
		vec![Algorithm::Es256, Algorithm::Rs256, Algorithm::EdDsa]
	);
}

// el material guardado es el que se entregó (solo cifrado)
pub async fn the_stored_material_is_exactly_the_encrypted_blob(
	uow: &dyn UnitOfWork,
	queries: &dyn KeyQueries,
) {
	let key = next(Algorithm::RsaOaep256, 8, 1);
	store(uow, &key).await;
	let (_, blob) = queries.private_material_sample().await.unwrap().unwrap();
	assert_eq!(blob, encrypted(8));
}

// ---- Lectura del material para firmar y descifrar (US-004, US-005) ----------

// la clave activa de un algoritmo y su material cifrado; la siguiente y la
// de otro algoritmo no cuentan
pub async fn active_material_is_the_active_key_of_that_algorithm(
	uow: &dyn UnitOfWork,
	material: &dyn KeyMaterialQueries,
) {
	assert!(
		material
			.active_material(Algorithm::Rs256)
			.await
			.unwrap()
			.is_none()
	);
	store(uow, &next(Algorithm::Rs256, 1, 10)).await;
	assert!(
		material
			.active_material(Algorithm::Rs256)
			.await
			.unwrap()
			.is_none(),
		"una clave siguiente no firma"
	);
	let key = active(Algorithm::Rs256, 2, 11);
	store(uow, &key).await;
	store(uow, &active(Algorithm::Es256, 3, 12)).await;
	let found = material
		.active_material(Algorithm::Rs256)
		.await
		.unwrap()
		.expect("activa");
	assert_eq!(&found.kid, key.kid());
	assert_eq!(found.algorithm, Algorithm::Rs256);
	assert_eq!(found.status, KeyStatus::Active);
	assert_eq!(found.encrypted, encrypted(2));
}

// por `kid`: siguiente, activa y retirada devuelven material; una clave
// retirada y luego expirada (material destruido) o desconocida, no
pub async fn material_by_kid_returns_published_keys_and_nothing_once_destroyed(
	uow: &dyn UnitOfWork,
	material: &dyn KeyMaterialQueries,
) {
	let upcoming = next(Algorithm::RsaOaep, 1, 10);
	let current = active(Algorithm::RsaOaep256, 2, 10);
	store(uow, &upcoming).await;
	store(uow, &current).await;
	let mut retired = active(Algorithm::Es256, 3, 10);
	retired.retire(ts(20), Actor::RotationScheduler).unwrap();
	store(uow, &retired).await;
	for (key, status) in [
		(&upcoming, KeyStatus::Next),
		(&current, KeyStatus::Active),
		(&retired, KeyStatus::Retired),
	] {
		let found = material
			.material_by_kid(key.kid())
			.await
			.unwrap()
			.expect("conserva el material");
		assert_eq!(found.status, status);
		assert_eq!(found.algorithm, key.algorithm());
	}
	let mut expired = active(Algorithm::EdDsa, 4, 10);
	expired.retire(ts(20), Actor::RotationScheduler).unwrap();
	expired.expire(ts(30), Actor::RotationScheduler).unwrap();
	store(uow, &expired).await;
	assert!(
		material
			.material_by_kid(expired.kid())
			.await
			.unwrap()
			.is_none(),
		"el material de una clave expirada se destruyó"
	);
	let unknown = active(Algorithm::Rs256, 9, 10);
	assert!(
		material
			.material_by_kid(unknown.kid())
			.await
			.unwrap()
			.is_none()
	);
}
