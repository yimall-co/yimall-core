//! Constructores de objetos de dominio para la suite de contrato. Solo usa
//! la API pública del crate.

use identity_provider::key_management::application::ports::UnitOfWork;
use identity_provider::key_management::domain::{
	Actor, Algorithm, AuditEvent, EncryptedPrivateKey, Key, NewKey, PublicJwk,
};
use identity_provider::shared_kernel::Timestamp;

pub fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

/// JWK válido para el algoritmo; `seed` lo hace distinto.
pub fn jwk(algorithm: Algorithm, seed: u8) -> PublicJwk {
	match algorithm {
		Algorithm::Rs256 | Algorithm::RsaOaep | Algorithm::RsaOaep256 => {
			let mut n = vec![seed; 256];
			n[0] = 0xC1;
			PublicJwk::rsa(&n, &[1, 0, 1]).expect("JWK RSA de prueba")
		}
		Algorithm::Es256 => {
			PublicJwk::ec_p256(&[seed; 32], &[seed.wrapping_add(1); 32]).expect("JWK EC de prueba")
		}
		Algorithm::EdDsa => PublicJwk::okp_ed25519(&[seed; 32]).expect("JWK OKP de prueba"),
	}
}

pub fn encrypted(seed: u8) -> EncryptedPrivateKey {
	EncryptedPrivateKey::new(1, [seed; 12], vec![seed; 40]).expect("material cifrado de prueba")
}

pub fn new_key(algorithm: Algorithm, seed: u8, at: i64) -> NewKey {
	NewKey {
		algorithm,
		public_jwk: jwk(algorithm, seed),
		private_key: encrypted(seed),
		generated_at: ts(at),
	}
}

pub fn active(algorithm: Algorithm, seed: u8, at: i64) -> Key {
	Key::register_active(new_key(algorithm, seed, at), Actor::RotationScheduler)
		.expect("clave activa de prueba")
}

pub fn next(algorithm: Algorithm, seed: u8, at: i64) -> Key {
	Key::register_next(new_key(algorithm, seed, at), Actor::RotationScheduler)
		.expect("clave siguiente de prueba")
}

/// Guarda la clave nueva con sus eventos de auditoría en una transacción.
pub async fn store(uow: &dyn UnitOfWork, key: &Key) {
	let mut key = key.clone();
	let mut tx = uow.begin().await.expect("transacción");
	tx.keys().insert(&key).await.expect("insertar");
	for event in key.pull_events() {
		tx.audit()
			.append(AuditEvent::from(&event))
			.await
			.expect("auditar");
	}
	tx.commit().await.expect("confirmar");
}
