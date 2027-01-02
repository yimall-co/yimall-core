//! Revocación por compromiso (US-009, FR-017..FR-020, BR-008).
//!
//! La clave sale del JWKS y su material privado se destruye (BR-008,
//! BR-010). Según su estado:
//!
//! - **activa** (FR-017): se descarta la siguiente del algoritmo, si existe,
//!   y se genera una clave nueva que se activa de inmediato, sin
//!   pre-publicación;
//! - **retirada** (FR-018): solo se revoca;
//! - **siguiente** (FR-019): se genera y publica otra siguiente de
//!   inmediato.
//!
//! Todo lo que cambia (y su auditoría, con el administrador como actor)
//! ocurre en **una** transacción: o se revoca y se repone, o no cambia nada.
//! La generación (costosa) ocurre antes de abrirla; si al abrirla el estado
//! ya no es el planeado (p. ej. el programador activó la siguiente entre
//! tanto), se vuelve a planear.

use std::sync::Arc;

use super::custody::Custody;
use super::key_factory::generate_new_key;
use super::ports::{
	AdminAuthenticator, Clock, KeyGenerator, PrivateKeyCipher, Transaction, UnitOfWork,
};
use super::published_events::record_audit;
use super::{KeyAdminError, KeyQueries, KeyView};
use crate::key_management::domain::{Actor, Algorithm, AuditEvent, Key, KeyStatus, Kid, NewKey};
use crate::shared_kernel::DomainError;

/// Veces que se vuelve a planear si el estado cambia bajo los pies.
const MAX_ATTEMPTS: u8 = 3;

/// Resultado de una revocación.
#[derive(Debug, Clone, PartialEq)]
pub struct RevokeOutcome {
	pub revoked: KeyView,
	/// La clave siguiente descartada al revocar la activa (FR-017).
	pub discarded: Option<KeyView>,
	/// La clave nueva generada en su lugar (FR-017, FR-019).
	pub replacement: Option<KeyView>,
}

pub struct RevokeKey {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	queries: Arc<dyn KeyQueries>,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
	clock: Arc<dyn Clock>,
}

/// El resultado de intentar una vez.
enum Attempt {
	Done(Box<RevokeOutcome>),
	/// El estado cambió entre planear y bloquear: volver a planear.
	Stale,
}

impl RevokeKey {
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

	/// Revoca la clave con ese `kid`.
	///
	/// - Sin autenticar: 401/403 primero (FR-036, FR-039).
	/// - `kid` inexistente o mal formado: `NotFound`; clave expirada,
	///   revocada o descartada: `KeyNotRevocable` (FR-020), sin cambios.
	/// - Si hace falta generar una clave y no hay custodia (FR-033):
	///   `CustodyUnavailable`. Revocar una retirada no genera nada y se
	///   permite también en modo degradado.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		kid: &str,
	) -> Result<RevokeOutcome, KeyAdminError> {
		let identity = self.authenticator.authenticate(authorization).await?;
		let actor = Actor::Administrator(identity.id().clone());
		let kid = Kid::parse(kid).map_err(|_| KeyAdminError::NotFound)?;
		for _ in 0..MAX_ATTEMPTS {
			match self.attempt(&kid, &actor).await? {
				Attempt::Done(outcome) => return Ok(*outcome),
				Attempt::Stale => {}
			}
		}
		Err(KeyAdminError::Unavailable(DomainError::unavailable(
			"la clave cambió de estado de forma concurrente",
		)))
	}

	async fn attempt(&self, kid: &Kid, actor: &Actor) -> Result<Attempt, KeyAdminError> {
		let planned = self
			.queries
			.list_keys()
			.await?
			.into_iter()
			.find(|key| &key.kid == kid)
			.ok_or(KeyAdminError::NotFound)?;
		if planned.status.is_terminal() {
			return Err(KeyAdminError::KeyNotRevocable);
		}
		let replacement = match planned.status {
			KeyStatus::Retired => None,
			_ => Some(self.generate(planned.algorithm).await?),
		};

		let mut tx = self.uow.begin().await?;
		let Some(mut key) = tx.keys().get(kid).await? else {
			return Err(KeyAdminError::NotFound);
		};
		// Bloqueada la clave, su estado es el definitivo para esta transacción.
		if key.status() != planned.status {
			return Ok(Attempt::Stale);
		}
		let now = self.clock.now();
		key.revoke(now, actor.clone())?;
		tx.keys().save(&key).await.map_err(stale_on_conflict)?;
		let mut outcome = RevokeOutcome {
			revoked: KeyView::from_key(&key),
			discarded: None,
			replacement: None,
		};
		let mut touched = vec![key];

		match (planned.status, replacement) {
			(KeyStatus::Active, Some(new_key)) => {
				// BR-008: la siguiente, si hay, se descarta antes de reponer.
				if let Some(mut next) = tx.keys().find_next(planned.algorithm).await? {
					next.discard(now, actor.clone())?;
					tx.keys().save(&next).await?;
					outcome.discarded = Some(KeyView::from_key(&next));
					touched.push(next);
				}
				let new = Key::register_active(with_time(new_key, now), actor.clone())?;
				outcome.replacement = Some(KeyView::from_key(&new));
				insert(tx.as_mut(), &new).await?;
				touched.push(new);
			}
			(KeyStatus::Next, Some(new_key)) => {
				let new = Key::register_next(with_time(new_key, now), actor.clone())?;
				outcome.replacement = Some(KeyView::from_key(&new));
				insert(tx.as_mut(), &new).await?;
				touched.push(new);
			}
			_ => {}
		}
		for key in &mut touched {
			for event in key.pull_events() {
				record_audit(tx.as_mut(), AuditEvent::from(&event)).await?;
			}
		}
		tx.commit().await?;
		Ok(Attempt::Done(Box::new(outcome)))
	}

	/// Genera la clave de reposición; sin custodia no se puede (FR-033).
	async fn generate(&self, algorithm: Algorithm) -> Result<NewKey, KeyAdminError> {
		let Custody::Available(cipher) = &self.custody else {
			return Err(KeyAdminError::CustodyUnavailable);
		};
		let cipher: &dyn PrivateKeyCipher = cipher.as_ref();
		Ok(generate_new_key(self.generator.as_ref(), cipher, algorithm, self.clock.now()).await?)
	}
}

/// La clave de reposición nace en el instante de la revocación, para que
/// todos los cambios de la operación compartan fecha.
fn with_time(mut new_key: NewKey, now: crate::shared_kernel::Timestamp) -> NewKey {
	new_key.generated_at = now;
	new_key
}

async fn insert(tx: &mut dyn Transaction, key: &Key) -> Result<(), KeyAdminError> {
	tx.keys().insert(key).await.map_err(stale_on_conflict)
}

/// Un conflicto de unicidad aquí significa que otra instancia cambió las
/// claves del algoritmo: no es un fallo de almacenamiento.
fn stale_on_conflict(error: DomainError) -> KeyAdminError {
	match error {
		DomainError::Conflict { .. } => KeyAdminError::Unavailable(DomainError::unavailable(
			"las claves del algoritmo cambiaron de forma concurrente",
		)),
		other => other.into(),
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use super::*;
	use crate::key_management::application::ports::KeyMaterialQueries as _;
	use crate::key_management::application::ports::{AdminAuthError, AdminAuthenticator};
	use crate::key_management::application::test_support::{Env, ScriptedAdmin, StatusSeed};
	use crate::key_management::application::{Custody, DegradedReason};
	use crate::key_management::domain::{
		Actor, AdministratorId, Algorithm, AuditEvent, AuditEventType, KeyStatus, Kid,
	};

	fn revoke_with(env: &Env, auth: Arc<dyn AdminAuthenticator>) -> RevokeKey {
		RevokeKey::new(
			auth,
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		)
	}

	fn revoke(env: &Env) -> RevokeKey {
		revoke_with(env, ScriptedAdmin::allowing())
	}

	async fn snapshot(env: &Env) -> (Vec<KeyView>, Vec<AuditEvent>) {
		let inventory = env.inventory();
		(
			inventory.keys().await.unwrap(),
			inventory.audit_events().await.unwrap(),
		)
	}

	async fn kid_of(env: &Env, algorithm: Algorithm, status: KeyStatus) -> Kid {
		env.inventory()
			.keys()
			.await
			.unwrap()
			.into_iter()
			.find(|key| key.algorithm == algorithm && key.status == status)
			.unwrap()
			.kid
	}

	async fn status_of(env: &Env, kid: &Kid) -> KeyStatus {
		env.store.stored_key(kid).unwrap().status()
	}

	fn admin() -> Actor {
		Actor::Administrator(AdministratorId::parse("admin-1").unwrap())
	}

	/// RS256 con una activa y una siguiente sembradas.
	async fn rs256_active_and_next() -> (Env, Kid, Kid) {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		env.seed_with_status(Algorithm::Rs256, 202, StatusSeed::Next)
			.await;
		let active = kid_of(&env, Algorithm::Rs256, KeyStatus::Active).await;
		let next = kid_of(&env, Algorithm::Rs256, KeyStatus::Next).await;
		(env, active, next)
	}

	// US-009 / FR-017 / BR-008: revocar la activa descarta la siguiente y
	// crea una activa nueva de inmediato
	#[tokio::test]
	async fn fr017_revoking_the_active_key_discards_the_next_and_activates_a_new_one() {
		let (env, active, next) = rs256_active_and_next().await;
		let before = snapshot(&env).await.1.len();
		let outcome = revoke(&env).handle(None, active.as_str()).await.unwrap();

		assert_eq!(status_of(&env, &active).await, KeyStatus::Revoked);
		assert!(
			!env.store
				.stored_key(&active)
				.unwrap()
				.has_private_material()
		);
		assert_eq!(status_of(&env, &next).await, KeyStatus::Discarded);
		assert!(!env.store.stored_key(&next).unwrap().has_private_material());
		let replacement = outcome.replacement.unwrap();
		assert_eq!(replacement.status, KeyStatus::Active);
		assert_eq!(replacement.activated_at, Some(env.clock_now()));
		assert_eq!(outcome.revoked.kid, active);
		assert_eq!(outcome.discarded.unwrap().kid, next);
		// la firma usará la nueva clave: es la activa del algoritmo
		let material = env
			.store
			.active_material(Algorithm::Rs256)
			.await
			.unwrap()
			.unwrap();
		assert_eq!(material.kid, replacement.kid);
		// sin clave siguiente: la nueva se activó sin pre-publicación
		let events = &snapshot(&env).await.1[before..];
		let types: Vec<_> = events.iter().map(AuditEvent::event_type).collect();
		assert_eq!(
			types,
			[
				AuditEventType::Revocation,
				AuditEventType::Discard,
				AuditEventType::Generation,
				AuditEventType::Activation,
			]
		);
		assert!(events.iter().all(|event| event.actor() == &admin()));
		assert_eq!(events[0].kid(), &active);
		assert_eq!(events[1].kid(), &next);
	}

	// FR-017: sin clave siguiente, solo revoca y crea la nueva
	#[tokio::test]
	async fn fr017_without_a_next_key_it_only_revokes_and_replaces() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Es256, 201, StatusSeed::Active)
			.await;
		let active = kid_of(&env, Algorithm::Es256, KeyStatus::Active).await;
		let before = snapshot(&env).await.1.len();
		let outcome = revoke(&env).handle(None, active.as_str()).await.unwrap();
		assert!(outcome.discarded.is_none());
		let types: Vec<_> = snapshot(&env).await.1[before..]
			.iter()
			.map(AuditEvent::event_type)
			.collect();
		assert_eq!(
			types,
			[
				AuditEventType::Revocation,
				AuditEventType::Generation,
				AuditEventType::Activation
			]
		);
	}

	// FR-018: revocar una retirada solo la saca; la activa sigue
	#[tokio::test]
	async fn fr018_revoking_a_retired_key_leaves_the_active_one() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 200, StatusSeed::Retired)
			.await;
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let retired = kid_of(&env, Algorithm::Rs256, KeyStatus::Retired).await;
		let active = kid_of(&env, Algorithm::Rs256, KeyStatus::Active).await;
		let before = snapshot(&env).await.1.len();
		let outcome = revoke(&env).handle(None, retired.as_str()).await.unwrap();
		assert_eq!(status_of(&env, &retired).await, KeyStatus::Revoked);
		assert!(
			!env.store
				.stored_key(&retired)
				.unwrap()
				.has_private_material()
		);
		assert_eq!(status_of(&env, &active).await, KeyStatus::Active);
		assert!(outcome.replacement.is_none() && outcome.discarded.is_none());
		assert_eq!(env.generator.calls(), 0);
		let types: Vec<_> = snapshot(&env).await.1[before..]
			.iter()
			.map(AuditEvent::event_type)
			.collect();
		assert_eq!(types, [AuditEventType::Revocation]);
	}

	// FR-019: revocar la siguiente genera y publica otra de inmediato
	#[tokio::test]
	async fn fr019_revoking_the_next_key_publishes_another_one_immediately() {
		let (env, active, next) = rs256_active_and_next().await;
		let before = snapshot(&env).await.1.len();
		let outcome = revoke(&env).handle(None, next.as_str()).await.unwrap();
		assert_eq!(status_of(&env, &next).await, KeyStatus::Revoked);
		assert_eq!(status_of(&env, &active).await, KeyStatus::Active);
		let replacement = outcome.replacement.unwrap();
		assert_eq!(replacement.status, KeyStatus::Next);
		assert_ne!(replacement.kid, next);
		assert_eq!(replacement.published_at, Some(env.clock_now()));
		let types: Vec<_> = snapshot(&env).await.1[before..]
			.iter()
			.map(AuditEvent::event_type)
			.collect();
		assert_eq!(
			types,
			[
				AuditEventType::Revocation,
				AuditEventType::Generation,
				AuditEventType::Publication
			]
		);
	}

	// FR-020: inexistente → NotFound; expirada, revocada o descartada →
	// KeyNotRevocable; sin cambios
	#[tokio::test]
	async fn fr020_unknown_and_final_state_keys_are_rejected_without_changes() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		for (seed, status) in [
			(210, StatusSeed::Expired),
			(211, StatusSeed::Revoked),
			(212, StatusSeed::Discarded),
		] {
			env.seed_with_status(Algorithm::EdDsa, seed, status).await;
		}
		let before = snapshot(&env).await;
		let calls = env.generator.calls();
		let terminal: Vec<Kid> = before
			.0
			.iter()
			.filter(|key| key.status.is_terminal())
			.map(|key| key.kid.clone())
			.collect();
		assert_eq!(terminal.len(), 3);
		for kid in &terminal {
			assert_eq!(
				revoke(&env).handle(None, kid.as_str()).await.unwrap_err(),
				KeyAdminError::KeyNotRevocable,
				"{kid}"
			);
		}
		let unknown = "A".repeat(43);
		for bad in [
			unknown.as_str(),
			"desconocido",
			"",
			"x".repeat(200).as_str(),
		] {
			assert_eq!(
				revoke(&env).handle(None, bad).await.unwrap_err(),
				KeyAdminError::NotFound,
				"{bad:?}"
			);
		}
		assert_eq!(snapshot(&env).await, before);
		assert_eq!(env.generator.calls(), calls);
	}

	// FR-036 / FR-039: sin autenticar, sin cambios, aunque el kid no exista
	#[tokio::test]
	async fn fr036_fr039_authentication_failures_change_nothing() {
		let (env, active, _) = rs256_active_and_next().await;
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
			let uc = revoke_with(&env, ScriptedAdmin::rejecting(error));
			assert_eq!(
				uc.handle(None, active.as_str()).await.unwrap_err(),
				expected
			);
			assert_eq!(uc.handle(None, "desconocido").await.unwrap_err(), expected);
		}
		assert_eq!(snapshot(&env).await, before);
		assert_eq!(env.generator.calls(), 0);
	}

	// FR-033: en modo degradado no se genera; solo cabe revocar sin reposición
	#[tokio::test]
	async fn fr033_degraded_mode_only_allows_revocations_that_need_no_generation() {
		let mut env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 200, StatusSeed::Retired)
			.await;
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		env.custody = Custody::Unavailable(DegradedReason::MasterKeyRejected);
		let retired = kid_of(&env, Algorithm::Rs256, KeyStatus::Retired).await;
		let active = kid_of(&env, Algorithm::Rs256, KeyStatus::Active).await;
		let before = snapshot(&env).await;
		assert_eq!(
			revoke(&env)
				.handle(None, active.as_str())
				.await
				.unwrap_err(),
			KeyAdminError::CustodyUnavailable
		);
		assert_eq!(snapshot(&env).await, before);
		revoke(&env).handle(None, retired.as_str()).await.unwrap();
		assert_eq!(status_of(&env, &retired).await, KeyStatus::Revoked);
		assert_eq!(status_of(&env, &active).await, KeyStatus::Active);
	}

	// Un fallo de generación o de almacenamiento no revoca nada: la clave
	// comprometida sigue activa y el administrador puede reintentar
	#[tokio::test]
	async fn a_generation_or_storage_failure_changes_nothing() {
		let (env, active, _) = rs256_active_and_next().await;
		let before = snapshot(&env).await;
		env.generator.fail_on(Algorithm::Rs256);
		assert!(matches!(
			revoke(&env)
				.handle(None, active.as_str())
				.await
				.unwrap_err(),
			KeyAdminError::Unavailable(_)
		));
		env.generator.heal();
		env.store.fail_next_commit();
		assert!(matches!(
			revoke(&env)
				.handle(None, active.as_str())
				.await
				.unwrap_err(),
			KeyAdminError::Unavailable(_)
		));
		assert_eq!(snapshot(&env).await, before);
		// y reintentar funciona
		assert!(revoke(&env).handle(None, active.as_str()).await.is_ok());
	}

	// NFR-007: dos revocaciones a la vez de la misma clave: una gana y la otra
	// la ve ya revocada; solo queda una activa
	#[tokio::test]
	async fn nfr007_two_concurrent_revocations_of_the_same_key_leave_one_active_key() {
		let (env, active, _) = rs256_active_and_next().await;
		let (a, b) = (revoke(&env), revoke(&env));
		let (ra, rb) = tokio::join!(
			a.handle(None, active.as_str()),
			b.handle(None, active.as_str())
		);
		let results = [ra, rb];
		assert_eq!(
			results.iter().filter(|r| r.is_ok()).count(),
			1,
			"{results:?}"
		);
		assert!(
			results
				.iter()
				.any(|r| matches!(r, Err(KeyAdminError::KeyNotRevocable)))
		);
		let keys = env.inventory().keys().await.unwrap();
		let active_count = keys
			.iter()
			.filter(|k| k.algorithm == Algorithm::Rs256 && k.status == KeyStatus::Active)
			.count();
		assert_eq!(active_count, 1);
		assert_eq!(keys.len(), 3, "la activa, la descartada y una sola nueva");
	}

	// La clave revocada no deja material ni en la salida
	#[tokio::test]
	async fn the_outcome_carries_no_private_material() {
		let (env, active, _) = rs256_active_and_next().await;
		let outcome = revoke(&env).handle(None, active.as_str()).await.unwrap();
		let rendered = format!("{outcome:?}");
		assert!(!rendered.contains("ciphertext"));
		assert!(!rendered.to_lowercase().contains("private"));
	}
}
