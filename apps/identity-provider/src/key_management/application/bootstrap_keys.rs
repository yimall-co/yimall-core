//! Arranque del inventario: garantiza una clave activa por algoritmo
//! (US-001, FR-001..FR-005, FR-033).

use std::sync::Arc;

use super::KeyQueries;
use super::custody::{Custody, DegradedReason};
use super::key_factory::generate_new_key;
use super::ports::{Clock, KeyGenerator, PrivateKeyCipher, UnitOfWork};
use super::published_events::record_audit;
use crate::key_management::domain::{Actor, Algorithm, AuditEvent, Key, Kid};
use crate::shared_kernel::DomainError;

/// Resultado del arranque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapOutcome {
	/// Hay una clave activa por algoritmo (o se generaron las que faltaban,
	/// en el orden de `Algorithm::ALL`).
	Ready { generated: Vec<Kid> },
	/// Modo degradado (FR-033): no se generó, activó ni rotó nada.
	Degraded(DegradedReason),
}

/// Caso de uso de arranque.
pub struct BootstrapKeys {
	uow: Arc<dyn UnitOfWork>,
	queries: Arc<dyn KeyQueries>,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
	clock: Arc<dyn Clock>,
}

impl BootstrapKeys {
	pub fn new(
		uow: Arc<dyn UnitOfWork>,
		queries: Arc<dyn KeyQueries>,
		generator: Arc<dyn KeyGenerator>,
		custody: Custody,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			uow,
			queries,
			generator,
			custody,
			clock,
		}
	}

	/// Garantiza una clave activa por algoritmo.
	///
	/// - Sin cifrador (clave maestra ausente o inválida) o con una clave
	///   maestra que no descifra el material guardado: modo degradado, sin
	///   tocar nada (FR-033).
	/// - Por cada algoritmo **sin ninguna clave generada** genera una y la
	///   activa de inmediato, sin pre-publicación (FR-003). Los algoritmos
	///   que ya tienen alguna clave no se tocan: reponer la activa de un
	///   algoritmo con claves es trabajo del programador de rotación (FR-014).
	/// - Con varias instancias a la vez gana una sola por algoritmo: la
	///   unicidad de la clave activa la hace cumplir el almacenamiento
	///   (NFR-007) y quien pierde descarta la suya.
	pub async fn run(&self) -> Result<BootstrapOutcome, DomainError> {
		let cipher = match &self.custody {
			Custody::Available(cipher) => cipher,
			Custody::Unavailable(reason) => return Ok(BootstrapOutcome::Degraded(*reason)),
		};
		if let Some((kid, material)) = self.queries.private_material_sample().await?
			&& cipher.decrypt(&kid, &material).is_err()
		{
			return Ok(BootstrapOutcome::Degraded(
				DegradedReason::MasterKeyRejected,
			));
		}
		let existing = self.queries.list_keys().await?;
		let mut generated = Vec::new();
		for algorithm in Algorithm::ALL {
			if existing.iter().any(|key| key.algorithm == algorithm) {
				continue;
			}
			if let Some(kid) = self
				.generate_and_activate(cipher.as_ref(), algorithm)
				.await?
			{
				generated.push(kid);
			}
		}
		Ok(BootstrapOutcome::Ready { generated })
	}

	/// `None` si otra instancia activó antes una clave de ese algoritmo.
	async fn generate_and_activate(
		&self,
		cipher: &dyn PrivateKeyCipher,
		algorithm: Algorithm,
	) -> Result<Option<Kid>, DomainError> {
		let new_key =
			generate_new_key(self.generator.as_ref(), cipher, algorithm, self.clock.now()).await?;
		let mut key = Key::register_active(new_key, Actor::RotationScheduler)?;
		let kid = key.kid().clone();
		let mut tx = self.uow.begin().await?;
		match tx.keys().insert(&key).await {
			Ok(()) => {}
			// Otra instancia ya activó una clave de este algoritmo.
			Err(DomainError::Conflict { .. }) => return Ok(None),
			Err(error) => return Err(error),
		}
		for event in key.pull_events() {
			record_audit(tx.as_mut(), AuditEvent::from(&event)).await?;
		}
		tx.commit().await?;
		Ok(Some(kid))
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;
	use std::sync::Arc;

	use super::*;
	use crate::key_management::application::test_support::*;
	use crate::key_management::domain::{AuditEventType, KeyStatus};
	use crate::key_management::infrastructure::memory::InMemoryStore;

	fn bootstrap(env: &Env) -> BootstrapKeys {
		BootstrapKeys::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		)
	}

	// US-001 / FR-003 / FR-001 / FR-002: primer arranque
	#[tokio::test]
	async fn first_boot_generates_and_activates_one_key_per_algorithm() {
		let env = Env::new();
		let outcome = bootstrap(&env).run().await.unwrap();
		let BootstrapOutcome::Ready { generated } = outcome else {
			panic!("se esperaba Ready");
		};
		assert_eq!(generated.len(), 5);
		let keys = env.inventory().keys().await.unwrap();
		assert_eq!(keys.len(), 5);
		for alg in Algorithm::ALL {
			let of_alg: Vec<_> = keys.iter().filter(|k| k.algorithm == alg).collect();
			assert_eq!(of_alg.len(), 1, "{alg:?}");
			assert_eq!(of_alg[0].status, KeyStatus::Active);
			assert_eq!(of_alg[0].key_use, alg.key_use());
		}
		// sin clave siguiente
		assert!(keys.iter().all(|k| k.status != KeyStatus::Next));
		// activadas de inmediato, sin pre-publicación
		assert!(keys.iter().all(|k| k.activated_at == Some(k.generated_at)));
	}

	// US-001: un arranque posterior no genera claves nuevas
	#[tokio::test]
	async fn a_second_boot_keeps_the_same_active_keys() {
		let env = Env::new();
		bootstrap(&env).run().await.unwrap();
		let before = env.inventory().keys().await.unwrap();
		let outcome = bootstrap(&env).run().await.unwrap();
		assert_eq!(outcome, BootstrapOutcome::Ready { generated: vec![] });
		assert_eq!(env.inventory().keys().await.unwrap(), before);
		assert_eq!(env.generator.calls(), 5);
	}

	// FR-003: solo genera los algoritmos que no tienen ninguna clave
	#[tokio::test]
	async fn only_the_algorithms_without_any_key_are_generated() {
		let env = Env::new();
		env.seed_active(Algorithm::Es256, 1).await;
		let outcome = bootstrap(&env).run().await.unwrap();
		let BootstrapOutcome::Ready { generated } = outcome else {
			panic!("se esperaba Ready");
		};
		assert_eq!(generated.len(), 4);
		assert_eq!(env.inventory().keys().await.unwrap().len(), 5);
	}

	// FR-005 / US-001: los kid son distintos
	#[tokio::test]
	async fn every_generated_key_has_a_distinct_kid() {
		let env = Env::new();
		bootstrap(&env).run().await.unwrap();
		let keys = env.inventory().keys().await.unwrap();
		let kids: HashSet<_> = keys.iter().map(|k| k.kid.clone()).collect();
		assert_eq!(kids.len(), 5);
	}

	// US-013 / FR-037: generación y activación auditadas por el programador
	#[tokio::test]
	async fn generation_and_activation_are_audited() {
		let env = Env::new();
		bootstrap(&env).run().await.unwrap();
		let events = env.inventory().audit_events().await.unwrap();
		assert_eq!(events.len(), 10);
		for alg in Algorithm::ALL {
			let of_alg: Vec<_> = events.iter().filter(|e| e.algorithm() == alg).collect();
			assert_eq!(of_alg.len(), 2, "{alg:?}");
			assert_eq!(of_alg[0].event_type(), AuditEventType::Generation);
			assert_eq!(of_alg[1].event_type(), AuditEventType::Activation);
			assert_eq!(of_alg[0].actor(), &Actor::RotationScheduler);
			assert_eq!(of_alg[0].occurred_at(), env.clock.now());
		}
	}

	// FR-031 / US-012: lo guardado es el material cifrado, que descifra con
	// la clave maestra y es PKCS#8 del generador
	#[tokio::test]
	async fn the_stored_material_is_encrypted_and_decrypts_with_the_master_key() {
		let env = Env::new();
		bootstrap(&env).run().await.unwrap();
		let view = env.inventory().keys().await.unwrap().remove(0);
		let stored = env.store.stored_key(&view.kid).unwrap();
		let encrypted = stored.private_key().unwrap();
		let plain = env.cipher().decrypt(&view.kid, encrypted).unwrap();
		assert_eq!(plain.expose(), env.generator.material_of(&view.public_jwk));
		// el texto cifrado no contiene el material en claro
		assert!(
			!encrypted
				.ciphertext()
				.windows(plain.expose().len())
				.any(|w| w == plain.expose())
		);
	}

	// FR-033: sin clave maestra, o con una inválida, no se genera nada
	#[tokio::test]
	async fn without_a_usable_master_key_nothing_is_generated() {
		for reason in [
			DegradedReason::MasterKeyMissing,
			DegradedReason::MasterKeyInvalid,
		] {
			let env = Env::with_custody(Custody::Unavailable(reason));
			let outcome = bootstrap(&env).run().await.unwrap();
			assert_eq!(outcome, BootstrapOutcome::Degraded(reason));
			assert!(env.inventory().keys().await.unwrap().is_empty());
			assert!(env.inventory().audit_events().await.unwrap().is_empty());
			assert_eq!(env.generator.calls(), 0);
		}
	}

	// FR-033 / US-012: la clave maestra no descifra lo guardado
	#[tokio::test]
	async fn a_master_key_that_does_not_decrypt_the_stored_material_degrades() {
		let env = Env::new();
		bootstrap(&env).run().await.unwrap();
		let before = env.inventory().keys().await.unwrap();
		let events_before = env.inventory().audit_events().await.unwrap().len();
		let wrong = Env::with_store_and_master(env.store.clone(), 9);
		let outcome = bootstrap(&wrong).run().await.unwrap();
		assert_eq!(
			outcome,
			BootstrapOutcome::Degraded(DegradedReason::MasterKeyRejected)
		);
		assert_eq!(wrong.inventory().keys().await.unwrap(), before);
		assert_eq!(
			wrong.inventory().audit_events().await.unwrap().len(),
			events_before
		);
	}

	// NFR-007: otra instancia ganó la carrera -> no hay dos activas
	#[tokio::test]
	async fn losing_the_race_for_an_algorithm_does_not_duplicate_the_active_key() {
		let env = Env::new();
		// Las dos instancias leyeron "sin claves" y generan a la vez: la
		// segunda inserción choca con la clave activa de la primera.
		let (a, b) = (bootstrap(&env), bootstrap(&env));
		let (ra, rb) = tokio::join!(a.run(), b.run());
		ra.unwrap();
		rb.unwrap();
		let keys = env.inventory().keys().await.unwrap();
		for alg in Algorithm::ALL {
			let active = keys
				.iter()
				.filter(|k| k.algorithm == alg && k.status == KeyStatus::Active)
				.count();
			assert_eq!(active, 1, "{alg:?}");
		}
		assert_eq!(keys.len(), 5);
		assert_eq!(env.inventory().audit_events().await.unwrap().len(), 10);
	}

	// FR-011-like: un fallo de generación no deja claves a medias
	#[tokio::test]
	async fn a_generation_failure_is_reported_and_stores_nothing_for_that_algorithm() {
		let env = Env::new();
		env.generator.fail_on(Algorithm::EdDsa);
		let error = bootstrap(&env).run().await.unwrap_err();
		assert!(matches!(error, DomainError::Unavailable { .. }));
		let keys = env.inventory().keys().await.unwrap();
		assert!(keys.iter().all(|k| k.algorithm != Algorithm::EdDsa));
		// lo anterior quedó completo (clave + auditoría)
		let events = env.inventory().audit_events().await.unwrap();
		assert_eq!(events.len(), keys.len() * 2);
		// reintentar tras el fallo completa lo que falta
		env.generator.heal();
		bootstrap(&env).run().await.unwrap();
		assert_eq!(env.inventory().keys().await.unwrap().len(), 5);
	}

	// US-013: un fallo al confirmar no deja clave ni auditoría
	#[tokio::test]
	async fn a_commit_failure_leaves_neither_key_nor_audit() {
		let env = Env::new();
		env.store.fail_next_commit();
		let error = bootstrap(&env).run().await.unwrap_err();
		assert!(matches!(error, DomainError::Unavailable { .. }));
		assert!(env.inventory().keys().await.unwrap().is_empty());
		assert!(env.inventory().audit_events().await.unwrap().is_empty());
	}

	// NFR-001: nada de lo observable lleva el material
	#[tokio::test]
	async fn outcomes_errors_and_views_do_not_reveal_private_material() {
		let env = Env::new();
		let outcome = bootstrap(&env).run().await.unwrap();
		let keys = env.inventory().keys().await.unwrap();
		let rendered = format!("{outcome:?} {keys:?}");
		for view in &keys {
			let material = env.generator.material_of(&view.public_jwk);
			let hex: String = material.iter().map(|b| format!("{b:02x}")).collect();
			assert!(!rendered.contains(&hex));
		}
		let _ = InMemoryStore::new();
	}
}
