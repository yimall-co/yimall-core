//! Generación de una clave nueva lista para guardarse: par de claves,
//! `kid` y material privado cifrado con la clave maestra (FR-004, FR-031).

use super::ports::{KeyGenerator, PrivateKeyCipher};
use crate::key_management::domain::{Algorithm, Kid, NewKey};
use crate::shared_kernel::{DomainError, Timestamp};

/// Genera el par de claves de `algorithm` y lo cifra. La generación (costosa)
/// ocurre antes de abrir ninguna transacción: no se retiene fila ni conexión
/// mientras se calcula. El material en claro se borra al soltarse.
pub(super) async fn generate_new_key(
	generator: &dyn KeyGenerator,
	cipher: &dyn PrivateKeyCipher,
	algorithm: Algorithm,
	generated_at: Timestamp,
) -> Result<NewKey, DomainError> {
	let pair = generator
		.generate(algorithm)
		.await
		.map_err(|_| DomainError::unavailable("no se pudo generar la clave"))?;
	let kid = Kid::from_public_jwk(&pair.public_jwk);
	let encrypted = cipher
		.encrypt(&kid, &pair.private_key)
		.map_err(|_| DomainError::unavailable("no se pudo cifrar el material privado"))?;
	Ok(NewKey {
		algorithm,
		public_jwk: pair.public_jwk.clone(),
		private_key: encrypted,
		generated_at,
	})
}
