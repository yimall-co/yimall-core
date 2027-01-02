//! Rotación manual de un algoritmo por el administrador (US-008, FR-015,
//! FR-016, FR-020, BR-005).
//!
//! Es una rotación normal: genera y publica la clave siguiente; 24 horas
//! después el programador de rotación la activa y retira la anterior
//! (FR-015, FR-007). Nada cambia si se rechaza (FR-016, FR-020).

use std::sync::Arc;

use super::custody::Custody;
use super::key_factory::generate_new_key;
use super::ports::{AdminAuthenticator, Clock, KeyGenerator, UnitOfWork};
use super::published_events::record_audit;
use super::{KeyAdminError, KeyQueries, KeyView};
use crate::key_management::domain::{Actor, Algorithm, AuditEvent, Key, KeyStatus};
use crate::shared_kernel::DomainError;

pub struct RotateAlgorithm {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	queries: Arc<dyn KeyQueries>,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
	clock: Arc<dyn Clock>,
}

impl RotateAlgorithm {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		queries: Arc<dyn KeyQueries>,
		generator: Arc<dyn KeyGenerator>,
		custody: Custody,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			uow,
			queries,
			generator,
			custody,
			clock,
		}
	}

	/// Genera y publica la clave siguiente de `algorithm` (el nombre exacto
	/// de BR-001 o BR-002) y devuelve su vista.
	///
	/// - Sin autenticar: 401/403 antes de cualquier otra comprobación
	///   (FR-036, FR-039).
	/// - Algoritmo desconocido o `none`: `UnsupportedAlgorithm` (FR-020).
	/// - Ya hay una clave siguiente: `RotationInProgress`, sin generar nada
	///   (FR-016). Si otra instancia gana la carrera entre la comprobación y
	///   la inserción, el índice único de la siguiente da el mismo resultado.
	/// - Modo degradado: no se genera (FR-033).
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		algorithm: &str,
	) -> Result<KeyView, KeyAdminError> {
		let identity = self.authenticator.authenticate(authorization).await?;
		let actor = Actor::Administrator(identity.id().clone());
		let algorithm =
			Algorithm::parse(algorithm).map_err(|_| KeyAdminError::UnsupportedAlgorithm)?;
		let Custody::Available(cipher) = &self.custody else {
			return Err(KeyAdminError::CustodyUnavailable);
		};
		// Comprobación sin bloqueo para no gastar una generación (costosa) si
		// ya hay una rotación en curso.
		if self
			.queries
			.list_keys()
			.await?
			.iter()
			.any(|key| key.algorithm == algorithm && key.status == KeyStatus::Next)
		{
			return Err(KeyAdminError::RotationInProgress);
		}
		let new_key = generate_new_key(
			self.generator.as_ref(),
			cipher.as_ref(),
			algorithm,
			self.clock.now(),
		)
		.await?;
		let mut key = Key::register_next(new_key, actor)?;
		let mut tx = self.uow.begin().await?;
		if tx.keys().find_next(algorithm).await?.is_some() {
			return Err(KeyAdminError::RotationInProgress);
		}
		match tx.keys().insert(&key).await {
			Ok(()) => {}
			Err(DomainError::Conflict { .. }) => return Err(KeyAdminError::RotationInProgress),
			Err(error) => return Err(error.into()),
		}
		for event in key.pull_events() {
			record_audit(tx.as_mut(), AuditEvent::from(&event)).await?;
		}
		tx.commit().await?;
		Ok(KeyView::from_key(&key))
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use super::*;
	use crate::key_management::application::RotationScheduler;
	use crate::key_management::application::ports::{AdminAuthError, AdminAuthenticator};
	use crate::key_management::application::test_support::{Env, ScriptedAdmin, StatusSeed};
	use crate::key_management::application::{DegradedReason, KeyView};
	use crate::key_management::domain::{Actor, Algorithm, AuditEvent, AuditEventType, KeyStatus};
	use crate::shared_kernel::Timestamp;

	const DAY: i64 = 86_400;
	const T0: i64 = 1_800_000_000;

	fn rotate_with(env: &Env, auth: Arc<dyn AdminAuthenticator>) -> RotateAlgorithm {
		RotateAlgorithm::new(
			auth,
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		)
	}

	fn rotate(env: &Env) -> RotateAlgorithm {
		rotate_with(env, ScriptedAdmin::allowing())
	}

	async fn snapshot(env: &Env) -> (Vec<KeyView>, Vec<AuditEvent>) {
		let inventory = env.inventory();
		(
			inventory.keys().await.unwrap(),
			inventory.audit_events().await.unwrap(),
		)
	}

	async fn of_status(env: &Env, algorithm: Algorithm, status: KeyStatus) -> Vec<KeyView> {
		env.inventory()
			.keys()
			.await
			.unwrap()
			.into_iter()
			.filter(|key| key.algorithm == algorithm && key.status == status)
			.collect()
	}

	// US-008 / FR-015: genera y publica la siguiente; 24 horas después el
	// programador la activa y retira la anterior
	#[tokio::test]
	async fn fr015_a_manual_rotation_publishes_the_next_key_and_activates_it_24_hours_later() {
		let env = Env::new();
		env.seed_with_status(Algorithm::EdDsa, 201, StatusSeed::Active)
			.await;
		let old = of_status(&env, Algorithm::EdDsa, KeyStatus::Active)
			.await
			.remove(0);
		env.clock.set(Timestamp::from_epoch_secs(T0 + 10 * DAY));

		let next = rotate(&env)
			.handle(Some("Bearer x"), "EdDSA")
			.await
			.unwrap();
		assert_eq!(next.status, KeyStatus::Next);
		assert_eq!(next.algorithm, Algorithm::EdDsa);
		assert_eq!(
			next.published_at,
			Some(Timestamp::from_epoch_secs(T0 + 10 * DAY))
		);
		assert_eq!(
			of_status(&env, Algorithm::EdDsa, KeyStatus::Active).await[0].kid,
			old.kid
		);

		let scheduler = RotationScheduler::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		);
		env.clock.set(Timestamp::from_epoch_secs(T0 + 11 * DAY - 1));
		scheduler.tick().await;
		assert_eq!(
			of_status(&env, Algorithm::EdDsa, KeyStatus::Next)
				.await
				.len(),
			1
		);
		env.clock.set(Timestamp::from_epoch_secs(T0 + 11 * DAY));
		scheduler.tick().await;
		assert_eq!(
			of_status(&env, Algorithm::EdDsa, KeyStatus::Active).await[0].kid,
			next.kid
		);
		assert_eq!(
			of_status(&env, Algorithm::EdDsa, KeyStatus::Retired).await[0].kid,
			old.kid
		);
	}

	// FR-037: generación y publicación auditadas con el administrador como actor
	#[tokio::test]
	async fn fr037_the_events_carry_the_administrator_as_actor() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let before = snapshot(&env).await.1.len();
		rotate(&env).handle(None, "RS256").await.unwrap();
		let events = &snapshot(&env).await.1[before..];
		let types: Vec<_> = events.iter().map(AuditEvent::event_type).collect();
		assert_eq!(
			types,
			[AuditEventType::Generation, AuditEventType::Publication]
		);
		let admin = Actor::Administrator(
			crate::key_management::domain::AdministratorId::parse("admin-1").unwrap(),
		);
		assert!(events.iter().all(|event| event.actor() == &admin));
	}

	// BR-001 / BR-002: también los algoritmos de cifrado
	#[tokio::test]
	async fn an_encryption_algorithm_can_be_rotated_too() {
		let env = Env::new();
		env.seed_with_status(Algorithm::RsaOaep256, 201, StatusSeed::Active)
			.await;
		let next = rotate(&env).handle(None, "RSA-OAEP-256").await.unwrap();
		assert_eq!(next.algorithm, Algorithm::RsaOaep256);
		assert_eq!(next.status, KeyStatus::Next);
	}

	// FR-016: con otra rotación en curso, 409 y nada cambia
	#[tokio::test]
	async fn fr016_a_rotation_in_progress_is_rejected_without_changes() {
		let env = Env::new();
		env.seed_with_status(Algorithm::EdDsa, 201, StatusSeed::Active)
			.await;
		env.seed_with_status(Algorithm::EdDsa, 202, StatusSeed::Next)
			.await;
		let before = snapshot(&env).await;
		let calls = env.generator.calls();
		assert_eq!(
			rotate(&env).handle(None, "EdDSA").await.unwrap_err(),
			KeyAdminError::RotationInProgress
		);
		assert_eq!(snapshot(&env).await, before);
		assert_eq!(env.generator.calls(), calls, "ni siquiera se genera");
	}

	// FR-020: un algoritmo no admitido, 400 y nada cambia
	#[tokio::test]
	async fn fr020_an_unsupported_algorithm_is_rejected_without_changes() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let before = snapshot(&env).await;
		for bad in ["PS256", "none", "", "rs256", "RS256 ", "HS256"] {
			assert_eq!(
				rotate(&env).handle(None, bad).await.unwrap_err(),
				KeyAdminError::UnsupportedAlgorithm,
				"{bad:?}"
			);
		}
		assert_eq!(snapshot(&env).await, before);
		assert_eq!(env.generator.calls(), 0);
	}

	// FR-036 / FR-039: sin autenticar, 401/403, sin cambios; la autenticación
	// va antes que cualquier otra comprobación
	#[tokio::test]
	async fn fr036_fr039_authentication_failures_change_nothing() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let before = snapshot(&env).await;
		for (error, expected) in [
			(
				AdminAuthError::Unauthenticated,
				KeyAdminError::Unauthenticated,
			),
			(AdminAuthError::Forbidden, KeyAdminError::Forbidden),
			(
				AdminAuthError::InsufficientUserAuthentication,
				KeyAdminError::InsufficientUserAuthentication,
			),
		] {
			let uc = rotate_with(&env, ScriptedAdmin::rejecting(error));
			// incluso con un algoritmo inválido, primero se autentica
			assert_eq!(uc.handle(None, "RS256").await.unwrap_err(), expected);
			assert_eq!(uc.handle(None, "PS256").await.unwrap_err(), expected);
		}
		assert_eq!(snapshot(&env).await, before);
		assert_eq!(env.generator.calls(), 0);
	}

	// FR-033: en modo degradado no se genera ni se rota
	#[tokio::test]
	async fn fr033_degraded_mode_does_not_rotate() {
		let mut env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		env.custody = crate::key_management::application::Custody::Unavailable(
			DegradedReason::MasterKeyMissing,
		);
		let before = snapshot(&env).await;
		assert_eq!(
			rotate(&env).handle(None, "RS256").await.unwrap_err(),
			KeyAdminError::CustodyUnavailable
		);
		assert_eq!(snapshot(&env).await, before);
	}

	// Un fallo de generación o de almacenamiento no cambia nada
	#[tokio::test]
	async fn a_generation_or_storage_failure_changes_nothing() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let before = snapshot(&env).await;
		env.generator.fail_on(Algorithm::Rs256);
		assert!(matches!(
			rotate(&env).handle(None, "RS256").await.unwrap_err(),
			KeyAdminError::Unavailable(_)
		));
		env.generator.heal();
		env.store.fail_next_commit();
		assert!(matches!(
			rotate(&env).handle(None, "RS256").await.unwrap_err(),
			KeyAdminError::Unavailable(_)
		));
		assert_eq!(snapshot(&env).await, before);
	}

	// NFR-007: dos rotaciones manuales a la vez dejan una sola siguiente
	#[tokio::test]
	async fn nfr007_two_concurrent_manual_rotations_leave_one_next_key() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let (a, b) = (rotate(&env), rotate(&env));
		let (ra, rb) = tokio::join!(a.handle(None, "RS256"), b.handle(None, "RS256"));
		let results = [ra, rb];
		assert_eq!(
			results.iter().filter(|r| r.is_ok()).count(),
			1,
			"{results:?}"
		);
		assert!(
			results
				.iter()
				.any(|r| matches!(r, Err(KeyAdminError::RotationInProgress)))
		);
		assert_eq!(
			of_status(&env, Algorithm::Rs256, KeyStatus::Next)
				.await
				.len(),
			1
		);
		assert_eq!(
			of_status(&env, Algorithm::Rs256, KeyStatus::Active)
				.await
				.len(),
			1
		);
	}
}
