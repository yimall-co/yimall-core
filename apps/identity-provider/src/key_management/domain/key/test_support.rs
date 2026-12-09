//! Constructores de pruebas del dominio.

use crate::key_management::domain::{
	Actor, AdministratorId, Algorithm, EncryptedPrivateKey, Key, NewKey, PublicJwk,
};
use crate::shared_kernel::Timestamp;

pub(crate) fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

pub(crate) fn admin() -> Actor {
	Actor::Administrator(AdministratorId::parse("admin-1").unwrap())
}

/// JWK de prueba válido para el algoritmo; `seed` lo hace distinto.
pub(crate) fn jwk_for(algorithm: Algorithm, seed: u8) -> PublicJwk {
	match algorithm {
		Algorithm::Rs256 | Algorithm::RsaOaep | Algorithm::RsaOaep256 => {
			let mut n = vec![seed; 256];
			n[0] = 0xC1;
			PublicJwk::rsa(&n, &[1, 0, 1]).unwrap()
		}
		Algorithm::Es256 => PublicJwk::ec_p256(&[seed; 32], &[seed.wrapping_add(1); 32]).unwrap(),
		Algorithm::EdDsa => PublicJwk::okp_ed25519(&[seed; 32]).unwrap(),
	}
}

pub(crate) fn encrypted(seed: u8) -> EncryptedPrivateKey {
	EncryptedPrivateKey::new(1, [seed; 12], vec![seed; 40]).unwrap()
}

pub(crate) fn new_key(algorithm: Algorithm, seed: u8, at: i64) -> NewKey {
	NewKey {
		algorithm,
		public_jwk: jwk_for(algorithm, seed),
		private_key: encrypted(seed),
		generated_at: ts(at),
	}
}

pub(crate) fn active_key(algorithm: Algorithm, seed: u8, at: i64) -> Key {
	Key::register_active(new_key(algorithm, seed, at), Actor::RotationScheduler).unwrap()
}

pub(crate) fn next_key(algorithm: Algorithm, seed: u8, at: i64) -> Key {
	Key::register_next(new_key(algorithm, seed, at), Actor::RotationScheduler).unwrap()
}
