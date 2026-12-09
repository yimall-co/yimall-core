//! Generación de claves con RustCrypto y el generador aleatorio del SO
//! (FR-004, BR-003). Sin OpenSSL ni código inseguro.

use async_trait::async_trait;
use ed25519_dalek::SigningKey as Ed25519SigningKey;
use ed25519_dalek::pkcs8::EncodePrivateKey as _;
use getrandom::SysRng;
use getrandom::rand_core::UnwrapErr;
use p256::ecdsa::SigningKey as P256SigningKey;
use p256::elliptic_curve::Generate as _;
use rsa::traits::PublicKeyParts as _;

use crate::key_management::application::ports::{
	GeneratedKeyPair, KeyGenerationError, KeyGenerator,
};
use crate::key_management::domain::{Algorithm, PrivateKeyDer, PublicJwk};

/// Tamaño del módulo RSA (BR-003).
const RSA_BITS: usize = 2048;

/// Generador de claves de producción. Los pasos costosos (la búsqueda de los
/// primos RSA) corren en el pool de bloqueo de Tokio (`spawn_blocking`).
#[derive(Debug, Clone, Copy, Default)]
pub struct RustCryptoKeyGenerator;

#[async_trait]
impl KeyGenerator for RustCryptoKeyGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		tokio::task::spawn_blocking(move || generate_blocking(algorithm))
			.await
			.map_err(|_| KeyGenerationError)?
	}
}

fn generate_blocking(algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
	match algorithm {
		Algorithm::Rs256 | Algorithm::RsaOaep | Algorithm::RsaOaep256 => generate_rsa(),
		Algorithm::Es256 => generate_p256(),
		Algorithm::EdDsa => generate_ed25519(),
	}
}

fn generate_rsa() -> Result<GeneratedKeyPair, KeyGenerationError> {
	let key = rsa::PrivateKey::new(&mut SysRng, RSA_BITS).map_err(|_| KeyGenerationError)?;
	let public_jwk =
		PublicJwk::rsa(&key.n_bytes(), &key.e_bytes()).map_err(|_| KeyGenerationError)?;
	let der = key.to_pkcs8_der().map_err(|_| KeyGenerationError)?;
	let private_key =
		PrivateKeyDer::new(der.as_bytes().to_vec()).map_err(|_| KeyGenerationError)?;
	Ok(GeneratedKeyPair {
		public_jwk,
		private_key,
	})
}

fn generate_p256() -> Result<GeneratedKeyPair, KeyGenerationError> {
	let key = P256SigningKey::try_generate().map_err(|_| KeyGenerationError)?;
	let point = key.verifying_key().to_sec1_point(false);
	let (Some(x), Some(y)) = (point.x(), point.y()) else {
		return Err(KeyGenerationError);
	};
	let public_jwk = PublicJwk::ec_p256(x, y).map_err(|_| KeyGenerationError)?;
	let der = key.to_pkcs8_der().map_err(|_| KeyGenerationError)?;
	let private_key =
		PrivateKeyDer::new(der.as_bytes().to_vec()).map_err(|_| KeyGenerationError)?;
	Ok(GeneratedKeyPair {
		public_jwk,
		private_key,
	})
}

fn generate_ed25519() -> Result<GeneratedKeyPair, KeyGenerationError> {
	let key = Ed25519SigningKey::generate(&mut UnwrapErr(SysRng));
	let public_jwk =
		PublicJwk::okp_ed25519(key.verifying_key().as_bytes()).map_err(|_| KeyGenerationError)?;
	let der = key.to_pkcs8_der().map_err(|_| KeyGenerationError)?;
	let private_key =
		PrivateKeyDer::new(der.as_bytes().to_vec()).map_err(|_| KeyGenerationError)?;
	Ok(GeneratedKeyPair {
		public_jwk,
		private_key,
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::key_management::domain::Kid;

	async fn generated(algorithm: Algorithm) -> GeneratedKeyPair {
		RustCryptoKeyGenerator.generate(algorithm).await.unwrap()
	}

	// FR-004 / BR-003: tipo y tamaño o curva según el algoritmo (JWK válido
	// para el algoritmo: RSA de 2048 bits, P-256, Ed25519)
	#[tokio::test]
	async fn every_algorithm_yields_a_jwk_that_fits_it() {
		for algorithm in Algorithm::ALL {
			let pair = generated(algorithm).await;
			assert!(pair.public_jwk.is_valid_for(algorithm), "{algorithm:?}");
			let jwk = pair.public_jwk.to_json();
			assert_eq!(jwk["kty"], algorithm.key_type().as_str());
			assert_eq!(jwk.get("crv").and_then(|c| c.as_str()), algorithm.curve());
			assert!(!pair.private_key.expose().is_empty());
		}
	}

	// FR-032: el JWK público no trae parámetros privados
	#[tokio::test]
	async fn the_public_jwk_carries_no_private_parameters() {
		for algorithm in Algorithm::ALL {
			let jwk = generated(algorithm).await.public_jwk.to_json();
			for private in ["d", "p", "q", "dp", "dq", "qi"] {
				assert!(jwk.get(private).is_none(), "{algorithm:?} {private}");
			}
		}
	}

	// FR-005: dos generaciones nunca comparten kid
	#[tokio::test]
	async fn two_generations_never_share_a_kid() {
		let a = generated(Algorithm::EdDsa).await;
		let b = generated(Algorithm::EdDsa).await;
		assert_ne!(
			Kid::from_public_jwk(&a.public_jwk),
			Kid::from_public_jwk(&b.public_jwk)
		);
		let c = generated(Algorithm::Es256).await;
		let d = generated(Algorithm::Es256).await;
		assert_ne!(
			Kid::from_public_jwk(&c.public_jwk),
			Kid::from_public_jwk(&d.public_jwk)
		);
	}

	// El PKCS#8 generado corresponde a la clave pública publicada
	#[tokio::test]
	async fn the_pkcs8_material_matches_the_public_jwk() {
		use rsa::pkcs8::DecodePrivateKey as _;
		let rsa_pair = generated(Algorithm::Rs256).await;
		let rsa_key = rsa::PrivateKey::from_pkcs8_der(rsa_pair.private_key.expose()).unwrap();
		assert_eq!(
			PublicJwk::rsa(&rsa_key.n_bytes(), &rsa_key.e_bytes()).unwrap(),
			rsa_pair.public_jwk
		);
		assert_eq!(rsa_key.n().bit_width(), 2048);

		let ec_pair = generated(Algorithm::Es256).await;
		let ec_key = P256SigningKey::from_pkcs8_der(ec_pair.private_key.expose()).unwrap();
		let point = ec_key.verifying_key().to_sec1_point(false);
		assert_eq!(
			PublicJwk::ec_p256(point.x().unwrap(), point.y().unwrap()).unwrap(),
			ec_pair.public_jwk
		);

		let ed_pair = generated(Algorithm::EdDsa).await;
		let ed_key = Ed25519SigningKey::from_pkcs8_der(ed_pair.private_key.expose()).unwrap();
		assert_eq!(
			PublicJwk::okp_ed25519(ed_key.verifying_key().as_bytes()).unwrap(),
			ed_pair.public_jwk
		);
	}
}
