//! Soportes de prueba de la capa de aplicación: generador determinista y
//! rápido (sin RSA real) y un entorno con adaptadores en memoria.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::KeyInventory;
use super::custody::Custody;
use super::ports::{GeneratedKeyPair, KeyGenerationError, KeyGenerator, PrivateKeyCipher};
use crate::key_management::domain::{Actor, Algorithm, Key, Kid, NewKey, PrivateKeyDer, PublicJwk};
use crate::key_management::infrastructure::crypto::{
	AesGcmPrivateKeyCipher, MasterKey, RustCryptoKeyGenerator,
};
use crate::key_management::infrastructure::memory::{InMemoryStore, ManualClock};
use crate::shared_kernel::Timestamp;

/// Genera JWK válidos (de los tamaños correctos) sin costo de cómputo y
/// "material privado" distinto por cada llamada.
#[derive(Default)]
pub(crate) struct FakeKeyGenerator {
	counter: AtomicUsize,
	failing: Mutex<Vec<Algorithm>>,
	materials: Mutex<HashMap<String, Vec<u8>>>,
}

impl FakeKeyGenerator {
	pub(crate) fn calls(&self) -> usize {
		self.counter.load(Ordering::SeqCst)
	}

	pub(crate) fn fail_on(&self, algorithm: Algorithm) {
		self.failing.lock().unwrap().push(algorithm);
	}

	pub(crate) fn heal(&self) {
		self.failing.lock().unwrap().clear();
	}

	/// El material "privado" generado junto a ese JWK público.
	pub(crate) fn material_of(&self, jwk: &PublicJwk) -> Vec<u8> {
		self.materials
			.lock()
			.unwrap()
			.get(&jwk.to_json().to_string())
			.cloned()
			.expect("material generado")
	}
}

#[async_trait]
impl KeyGenerator for FakeKeyGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		if self.failing.lock().unwrap().contains(&algorithm) {
			return Err(KeyGenerationError);
		}
		// Cede el turno: así dos arranques concurrentes se intercalan.
		tokio::task::yield_now().await;
		let n = self.counter.fetch_add(1, Ordering::SeqCst);
		let seed = u8::try_from(n % 250).unwrap_or(0) + 1;
		let jwk = match algorithm {
			Algorithm::Rs256 | Algorithm::RsaOaep | Algorithm::RsaOaep256 => {
				let mut modulus = vec![seed; 256];
				modulus[0] = 0xC1;
				modulus[1] = u8::try_from(n / 250 % 250).unwrap_or(0);
				PublicJwk::rsa(&modulus, &[1, 0, 1]).unwrap()
			}
			Algorithm::Es256 => {
				PublicJwk::ec_p256(&[seed; 32], &[seed.wrapping_add(1); 32]).unwrap()
			}
			Algorithm::EdDsa => PublicJwk::okp_ed25519(&[seed; 32]).unwrap(),
		};
		let mut material = format!("pkcs8-de-prueba-{n}-").into_bytes();
		material.extend_from_slice(&[0xA5; 48]);
		self.materials
			.lock()
			.unwrap()
			.insert(jwk.to_json().to_string(), material.clone());
		Ok(GeneratedKeyPair {
			public_jwk: jwk,
			private_key: PrivateKeyDer::new(material).unwrap(),
		})
	}
}

pub(crate) fn master_key(seed: u8) -> MasterKey {
	MasterKey::from_base64(&STANDARD.encode([seed; 32])).unwrap()
}

/// Almacén, generador, reloj y custodia de una prueba.
pub(crate) struct Env {
	pub(crate) store: InMemoryStore,
	pub(crate) generator: Arc<FakeKeyGenerator>,
	pub(crate) clock: Arc<ManualClock>,
	pub(crate) custody: Custody,
	master_seed: u8,
}

impl Env {
	pub(crate) fn new() -> Self {
		Self::with_store_and_master(InMemoryStore::new(), 1)
	}

	pub(crate) fn with_custody(custody: Custody) -> Self {
		Self {
			custody,
			..Self::new()
		}
	}

	/// Otro proceso con el mismo almacén y otra clave maestra.
	pub(crate) fn with_store_and_master(store: InMemoryStore, seed: u8) -> Self {
		let cipher: Arc<dyn PrivateKeyCipher> =
			Arc::new(AesGcmPrivateKeyCipher::new(&master_key(seed)));
		Self {
			store,
			generator: Arc::new(FakeKeyGenerator::default()),
			clock: Arc::new(ManualClock::new(Timestamp::from_epoch_secs(1_800_000_000))),
			custody: Custody::Available(cipher),
			master_seed: seed,
		}
	}

	/// El instante actual del reloj de la prueba.
	pub(crate) fn clock_now(&self) -> Timestamp {
		use super::ports::Clock as _;
		self.clock.now()
	}

	pub(crate) fn cipher(&self) -> AesGcmPrivateKeyCipher {
		AesGcmPrivateKeyCipher::new(&master_key(self.master_seed))
	}

	pub(crate) fn inventory(&self) -> KeyInventory {
		KeyInventory::new(Arc::new(self.store.clone()))
	}

	/// Guarda una clave activa del algoritmo directamente, como si ya
	/// existiera de un arranque anterior.
	pub(crate) async fn seed_active(&self, algorithm: Algorithm, seed: u8) {
		self.seed_with_status(algorithm, seed, StatusSeed::Active)
			.await;
	}

	/// Guarda una clave de prueba (JWK sintético, material de relleno) en el
	/// estado pedido.
	pub(crate) async fn seed_with_status(
		&self,
		algorithm: Algorithm,
		seed: u8,
		status: StatusSeed,
	) {
		let jwk = jwk_for(algorithm, seed);
		let material = PrivateKeyDer::new(vec![seed; 40]).unwrap();
		self.seed_material(algorithm, jwk, material, status).await;
	}

	/// Genera una clave **real** (RustCrypto), la guarda cifrada en el estado
	/// pedido y devuelve su `kid`, su JWK y el PKCS#8 en claro para que la
	/// prueba verifique o cifre con ella.
	pub(crate) async fn seed_real(
		&self,
		algorithm: Algorithm,
		status: StatusSeed,
	) -> (Kid, PublicJwk, PrivateKeyDer) {
		use super::ports::KeyGenerator as _;
		let pair = RustCryptoKeyGenerator.generate(algorithm).await.unwrap();
		let kid = Kid::from_public_jwk(&pair.public_jwk);
		self.seed_material(
			algorithm,
			pair.public_jwk.clone(),
			pair.private_key.clone(),
			status,
		)
		.await;
		(kid, pair.public_jwk, pair.private_key)
	}

	async fn seed_material(
		&self,
		algorithm: Algorithm,
		jwk: PublicJwk,
		material: PrivateKeyDer,
		status: StatusSeed,
	) {
		use super::ports::{Clock as _, UnitOfWork as _};
		let kid = Kid::from_public_jwk(&jwk);
		let encrypted = self.cipher().encrypt(&kid, &material).unwrap();
		let now = self.clock.now();
		let new_key = NewKey {
			algorithm,
			public_jwk: jwk,
			private_key: encrypted,
			generated_at: now,
		};
		let actor = Actor::RotationScheduler;
		let mut key = match status {
			StatusSeed::Next | StatusSeed::Discarded => Key::register_next(new_key, actor.clone()),
			_ => Key::register_active(new_key, actor.clone()),
		}
		.unwrap();
		match status {
			StatusSeed::Active | StatusSeed::Next => {}
			StatusSeed::Retired => key.retire(now, actor.clone()).unwrap(),
			StatusSeed::Expired => {
				key.retire(now, actor.clone()).unwrap();
				key.expire(now, actor.clone()).unwrap();
			}
			StatusSeed::Revoked => key.revoke(now, actor.clone()).unwrap(),
			StatusSeed::Discarded => key.discard(now, actor.clone()).unwrap(),
		}
		let mut tx = self.store.begin().await.unwrap();
		tx.keys().insert(&key).await.unwrap();
		for event in key.pull_events() {
			tx.audit().append((&event).into()).await.unwrap();
		}
		tx.commit().await.unwrap();
	}
}

/// Estado en que una prueba deja una clave sembrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusSeed {
	Active,
	Next,
	Retired,
	Expired,
	Revoked,
	Discarded,
}

/// JWK sintético válido para el algoritmo; `seed` lo hace distinto.
pub(crate) fn jwk_for(algorithm: Algorithm, seed: u8) -> PublicJwk {
	match algorithm {
		Algorithm::Es256 => PublicJwk::ec_p256(&[seed; 32], &[seed; 32]).unwrap(),
		Algorithm::EdDsa => PublicJwk::okp_ed25519(&[seed; 32]).unwrap(),
		_ => {
			let mut n = vec![seed; 256];
			n[0] = 0xC1;
			PublicJwk::rsa(&n, &[1, 0, 1]).unwrap()
		}
	}
}

/// Autenticador de prueba: autentica siempre como `admin-1` o rechaza
/// siempre con el error dado.
pub(crate) struct ScriptedAdmin(pub(crate) Result<(), super::ports::AdminAuthError>);

impl ScriptedAdmin {
	pub(crate) fn allowing() -> Arc<dyn super::ports::AdminAuthenticator> {
		Arc::new(Self(Ok(())))
	}

	pub(crate) fn rejecting(
		error: super::ports::AdminAuthError,
	) -> Arc<dyn super::ports::AdminAuthenticator> {
		Arc::new(Self(Err(error)))
	}
}

#[async_trait::async_trait]
impl super::ports::AdminAuthenticator for ScriptedAdmin {
	async fn authenticate(
		&self,
		_: Option<&str>,
	) -> Result<super::ports::AdminIdentity, super::ports::AdminAuthError> {
		self.0.map(|()| {
			super::ports::AdminIdentity::new(
				crate::key_management::domain::AdministratorId::parse("admin-1").unwrap(),
			)
		})
	}
}
