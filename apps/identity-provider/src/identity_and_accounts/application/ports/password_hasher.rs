//! Puerto de hash de contraseñas (BR-026, NFR-004).

use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::domain::{CandidatePassword, PasswordHash};

/// Fallo del hasher. Nunca lleva la contraseña ni el hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PasswordHashError {
	/// El hash guardado no se puede interpretar: dato corrupto.
	#[error("el hash guardado no tiene un formato válido")]
	MalformedHash,
	/// El cálculo falló (memoria, aleatoriedad, hilo): reintentar o escalar.
	#[error("no se pudo calcular el hash de la contraseña")]
	Unavailable,
}

#[async_trait]
pub trait PasswordHasher: Send + Sync {
	/// Hash con sal aleatoria única.
	async fn hash(&self, password: &CandidatePassword) -> Result<PasswordHash, PasswordHashError>;

	/// `Ok(true)` si la contraseña corresponde al hash; `Ok(false)` si no.
	async fn verify(
		&self,
		password: &CandidatePassword,
		hash: &PasswordHash,
	) -> Result<bool, PasswordHashError>;

	/// ¿El hash se calculó con parámetros inferiores a los vigentes? Si sí,
	/// quien verifica con éxito debe volver a guardarlo (rehash).
	fn needs_rehash(&self, hash: &PasswordHash) -> bool;
}
