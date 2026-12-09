//! Puerto de generación de claves.

use async_trait::async_trait;
use thiserror::Error;

use crate::key_management::domain::{Algorithm, PrivateKeyDer, PublicJwk};

/// Un par de claves recién generado: la parte pública como JWK y la privada
/// en PKCS#8 DER (solo en memoria, zeroizada al soltarla).
#[derive(Debug)]
pub struct GeneratedKeyPair {
	pub public_jwk: PublicJwk,
	pub private_key: PrivateKeyDer,
}

/// La generación falló. No lleva detalle: nunca debe arrastrar material.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("no se pudo generar la clave")]
pub struct KeyGenerationError;

/// Genera el par de claves de un algoritmo con el tamaño o la curva de
/// BR-003 (FR-004): RSA de 2048 bits, P-256 o Ed25519. Es asíncrono porque
/// la generación RSA es costosa en CPU y no debe bloquear el ejecutor.
#[async_trait]
pub trait KeyGenerator: Send + Sync {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError>;
}
