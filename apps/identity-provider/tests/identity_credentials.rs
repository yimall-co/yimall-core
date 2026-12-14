//! US-011 (FR-036, FR-037, BR-003, NFR-007): el caso de uso
//! `VerifyCredentials` que usa `authentication`. Se ejecuta **siempre**
//! contra memoria y, con `TEST_DATABASE_URL`, contra PostgreSQL (cada prueba
//! en un esquema propio). Las pruebas con Argon2id real están aparte.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use backends::{MemoryBackend, PgBackend};
use harness::{Harness, OTHER_PASSWORD, PASSWORD};
use identity_provider::identity_and_accounts::application::{
	CredentialsOutcome, VerifiedCredentials, VerifyCredentials,
};
use identity_provider::identity_and_accounts::domain::{AccountState, AdminRole, SecretText};

const ANA: &str = "ana@yimall.co";
const EVA: &str = "eva@yimall.co";

async fn verify(h: &Harness, email: &str, password: &str) -> CredentialsOutcome {
	h.credentials
		.execute(email, &SecretText::new(password))
		.await
		.expect("sin fallo de almacenamiento")
}

fn work(h: &Harness) -> (usize, usize) {
	(
		h.hasher.verifies.load(Ordering::SeqCst),
		h.hasher.hashes.load(Ordering::SeqCst),
	)
}

mod flows {
	use super::*;

	// US-011 @FR-036: correcta con cada estado que puede autenticarse; el
	// correo se compara sin distinguir mayúsculas
	pub async fn a_correct_password_returns_the_sub_and_the_state(h: Harness) {
		for (email, state) in [
			("activa@yimall.co", AccountState::Active),
			("desactivada@yimall.co", AccountState::Deactivated),
			("borrado@yimall.co", AccountState::PendingDeletion),
		] {
			let account = h
				.seed_credentials(email, PASSWORD, state, AdminRole::NotGranted)
				.await;
			let outcome = verify(&h, &email.to_uppercase(), PASSWORD).await;
			assert_eq!(
				outcome,
				CredentialsOutcome::Verified(VerifiedCredentials {
					sub: account.id().clone(),
					state,
				}),
				"{state:?}"
			);
		}
	}

	// US-011 @FR-036 @FR-037 @BR-003: una sola respuesta negativa
	pub async fn every_negative_answer_is_the_same_uniform_rejection(h: Harness) {
		h.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		h.seed_credentials(EVA, PASSWORD, AccountState::Pending, AdminRole::NotGranted)
			.await;
		h.seed_credentials(
			"borrada@yimall.co",
			PASSWORD,
			AccountState::Deleted,
			AdminRole::NotGranted,
		)
		.await;
		for (email, password) in [
			(ANA, OTHER_PASSWORD),
			("nadie@yimall.co", PASSWORD),
			(EVA, PASSWORD),
			("borrada@yimall.co", PASSWORD),
			("no-es-un-correo", PASSWORD),
			("", ""),
			(ANA, ""),
		] {
			assert_eq!(
				verify(&h, email, password).await,
				CredentialsOutcome::Rejected,
				"{email:?}"
			);
		}
	}

	// US-011 @NFR-007: cada camino hace exactamente una verificación; el
	// hash ficticio se calcula una sola vez con el mismo hasher
	pub async fn every_path_costs_one_verification_and_the_dummy_hash_is_made_once(h: Harness) {
		h.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		h.seed_credentials(EVA, PASSWORD, AccountState::Pending, AdminRole::NotGranted)
			.await;
		let mut hashes_seen = 0;
		for (email, password) in [
			(ANA, PASSWORD),
			(ANA, OTHER_PASSWORD),
			("nadie@yimall.co", PASSWORD),
			(EVA, PASSWORD),
			("no-es-un-correo", PASSWORD),
			("nadie@yimall.co", OTHER_PASSWORD),
		] {
			let (verifies_before, hashes_before) = work(&h);
			verify(&h, email, password).await;
			let (verifies_after, hashes_after) = work(&h);
			assert_eq!(verifies_after - verifies_before, 1, "{email:?}");
			hashes_seen += hashes_after - hashes_before;
		}
		assert_eq!(hashes_seen, 1, "el hash ficticio se calcula una sola vez");
	}

	// US-011 @FR-036: sin rehash pendiente no se escribe nada
	pub async fn a_verification_without_a_stale_hash_changes_nothing(h: Harness) {
		let seeded = h
			.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		verify(&h, ANA, PASSWORD).await;
		let stored = h.account(ANA).await.unwrap();
		assert_eq!(stored.password_hash(), seeded.password_hash());
	}

	// BR-026: con parámetros nuevos, la verificación correcta rehashea en
	// silencio; la contraseña sigue valiendo y la fecha del perfil no cambia
	pub async fn a_correct_password_with_a_stale_hash_is_rehashed(h: Harness) {
		let seeded = h
			.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::Granted)
			.await;
		h.hasher.rehash_wanted.store(true, Ordering::SeqCst);
		assert!(matches!(
			verify(&h, ANA, PASSWORD).await,
			CredentialsOutcome::Verified(_)
		));
		let stored = h.account(ANA).await.unwrap();
		assert_ne!(stored.password_hash(), seeded.password_hash());
		assert_eq!(stored.updated_at(), seeded.updated_at());
		assert_eq!(stored.state(), AccountState::Active);
		assert_eq!(stored.admin_role(), AdminRole::Granted);
		// la contraseña sigue siendo la misma
		h.hasher.rehash_wanted.store(false, Ordering::SeqCst);
		assert!(matches!(
			verify(&h, ANA, PASSWORD).await,
			CredentialsOutcome::Verified(_)
		));
		assert_eq!(
			verify(&h, ANA, OTHER_PASSWORD).await,
			CredentialsOutcome::Rejected
		);
	}

	// una contraseña incorrecta nunca rehashea
	pub async fn a_wrong_password_is_never_rehashed(h: Harness) {
		let seeded = h
			.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		h.hasher.rehash_wanted.store(true, Ordering::SeqCst);
		assert_eq!(
			verify(&h, ANA, OTHER_PASSWORD).await,
			CredentialsOutcome::Rejected
		);
		assert_eq!(
			h.account(ANA).await.unwrap().password_hash(),
			seeded.password_hash()
		);
	}

	// el rehash es oportunista: si no se puede, el acceso no se niega
	pub async fn a_failed_rehash_does_not_deny_a_verified_login(h: Harness) {
		let seeded = h
			.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		h.hasher.rehash_wanted.store(true, Ordering::SeqCst);
		h.hasher.fail_hash.store(true, Ordering::SeqCst);
		assert!(matches!(
			verify(&h, ANA, PASSWORD).await,
			CredentialsOutcome::Verified(_)
		));
		assert_eq!(
			h.account(ANA).await.unwrap().password_hash(),
			seeded.password_hash()
		);
	}

	// BR-026: el rehash no pisa un cambio de contraseña ocurrido entre la
	// lectura y la escritura
	pub async fn a_rehash_never_overwrites_a_concurrent_password_change(h: Harness) {
		use async_trait::async_trait;
		use identity_provider::identity_and_accounts::application::ports::{
			PasswordHashError, PasswordHasher,
		};
		use identity_provider::identity_and_accounts::domain::{CandidatePassword, PasswordHash};
		use std::sync::atomic::AtomicBool;

		/// Al calcular el hash nuevo (justo antes de escribir), otra
		/// operación cambia la contraseña de la cuenta.
		struct Racing {
			inner: harness::FastHasher,
			harness_uow:
				Arc<dyn identity_provider::identity_and_accounts::application::ports::UnitOfWork>,
			replacement: identity_provider::identity_and_accounts::domain::Account,
			done: AtomicBool,
		}

		#[async_trait]
		impl PasswordHasher for Racing {
			async fn hash(&self, p: &CandidatePassword) -> Result<PasswordHash, PasswordHashError> {
				if !self.done.swap(true, Ordering::SeqCst) {
					let mut tx = self.harness_uow.begin().await.unwrap();
					tx.accounts().save(&self.replacement).await.unwrap();
					tx.commit().await.unwrap();
				}
				self.inner.hash(p).await
			}
			async fn verify(
				&self,
				p: &CandidatePassword,
				hash: &PasswordHash,
			) -> Result<bool, PasswordHashError> {
				self.inner.verify(p, hash).await
			}
			fn needs_rehash(&self, hash: &PasswordHash) -> bool {
				self.inner.needs_rehash(hash)
			}
		}

		let mut changed = h
			.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		let new_hash = h
			.hasher
			.hash(&identity_provider::identity_and_accounts::domain::CandidatePassword::for_verification(
				OTHER_PASSWORD,
			))
			.await
			.unwrap();
		changed.rehash_password(new_hash.clone());
		// la cuenta guardada vuelve a la contraseña original para que la
		// verificación inicial funcione; el cambio llega durante el rehash
		let racing = Racing {
			inner: h.hasher.clone(),
			harness_uow: Arc::clone(&h.unit_of_work),
			replacement: changed,
			done: AtomicBool::new(false),
		};
		h.hasher.rehash_wanted.store(true, Ordering::SeqCst);
		// el hash ficticio no se usa aquí (la cuenta existe y está activa)
		let verifier = VerifyCredentials::new(
			Arc::new(racing),
			Arc::clone(&h.unit_of_work),
			h.clock.clone(),
		);
		assert!(matches!(
			verifier
				.execute(ANA, &SecretText::new(PASSWORD))
				.await
				.unwrap(),
			CredentialsOutcome::Verified(_)
		));
		assert_eq!(h.account(ANA).await.unwrap().password_hash(), &new_hash);
	}

	// NFR-008: ni el resultado ni los errores llevan la contraseña ni el hash
	pub async fn nothing_secret_appears_in_debug_output(h: Harness) {
		h.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
			.await;
		let hash = h
			.account(ANA)
			.await
			.unwrap()
			.password_hash()
			.as_phc()
			.to_owned();
		for password in [PASSWORD, OTHER_PASSWORD] {
			let rendered = format!("{:?}", verify(&h, ANA, password).await);
			assert!(!rendered.contains(password));
			assert!(!rendered.contains(&hash));
		}
		assert_eq!(format!("{:?}", SecretText::new(PASSWORD)), "<redacted>");
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					flows::$name(Harness::new(backend.uow())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					flows::$name(Harness::new(backend.uow())).await;
				}
			)+
		}
	};
}

flow_tests!(
	a_correct_password_returns_the_sub_and_the_state,
	every_negative_answer_is_the_same_uniform_rejection,
	every_path_costs_one_verification_and_the_dummy_hash_is_made_once,
	a_verification_without_a_stale_hash_changes_nothing,
	a_correct_password_with_a_stale_hash_is_rehashed,
	a_wrong_password_is_never_rehashed,
	a_failed_rehash_does_not_deny_a_verified_login,
	a_rehash_never_overwrites_a_concurrent_password_change,
	nothing_secret_appears_in_debug_output,
);

// Con Argon2id real: la verificación funciona, el rechazo es el mismo y un
// hash con parámetros anteriores se actualiza a los vigentes.
#[tokio::test(flavor = "multi_thread")]
async fn with_real_argon2id_verification_and_rehash_work() {
	use identity_provider::identity_and_accounts::application::ports::PasswordHasher;
	use identity_provider::identity_and_accounts::domain::CandidatePassword;
	use identity_provider::identity_and_accounts::infrastructure::{
		Argon2Settings, Argon2idPasswordHasher,
	};

	let backend = MemoryBackend::new();
	let h = Harness::new(backend.uow());
	let old = Argon2idPasswordHasher::default();
	let seeded_hash = old
		.hash(&CandidatePassword::for_verification(PASSWORD))
		.await
		.unwrap();
	let mut account = h
		.seed_credentials(ANA, PASSWORD, AccountState::Active, AdminRole::NotGranted)
		.await;
	account.rehash_password(seeded_hash.clone());
	h.save(&account).await;

	let stronger = Argon2idPasswordHasher::new(Argon2Settings::new(19 * 1024, 3, 1).unwrap());
	let verifier = VerifyCredentials::new(
		Arc::new(stronger),
		Arc::clone(&h.unit_of_work),
		h.clock.clone(),
	);
	assert!(matches!(
		verifier
			.execute("ANA@yimall.co", &SecretText::new(PASSWORD))
			.await
			.unwrap(),
		CredentialsOutcome::Verified(_)
	));
	let stored = h.account(ANA).await.unwrap();
	assert_ne!(stored.password_hash(), &seeded_hash);
	assert!(stored.password_hash().as_phc().contains("t=3"));

	for (email, password) in [(ANA, OTHER_PASSWORD), ("nadie@yimall.co", PASSWORD)] {
		assert_eq!(
			verifier
				.execute(email, &SecretText::new(password))
				.await
				.unwrap(),
			CredentialsOutcome::Rejected
		);
	}
}
