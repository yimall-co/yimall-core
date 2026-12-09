//! Puerto de lectura (CQRS-lite): consultas sin transacción ni bloqueo.

use async_trait::async_trait;

use crate::key_management::domain::{
	Algorithm, AuditEvent, EncryptedPrivateKey, Key, KeyStatus, KeyType, KeyUse, Kid, PublicJwk,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Vista de una clave **sin material privado** (FR-032, FR-034): ni el
/// cifrado ni su forma. Es lo que ven el inventario y, más adelante, el
/// JWKS y la API de administración.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyView {
	pub kid: Kid,
	pub algorithm: Algorithm,
	pub key_use: KeyUse,
	pub key_type: KeyType,
	pub status: KeyStatus,
	pub public_jwk: PublicJwk,
	pub generated_at: Timestamp,
	pub published_at: Option<Timestamp>,
	pub activated_at: Option<Timestamp>,
	pub retired_at: Option<Timestamp>,
	pub expired_at: Option<Timestamp>,
	pub revoked_at: Option<Timestamp>,
	pub discarded_at: Option<Timestamp>,
}

impl KeyView {
	pub fn from_key(key: &Key) -> Self {
		Self {
			kid: key.kid().clone(),
			algorithm: key.algorithm(),
			key_use: key.algorithm().key_use(),
			key_type: key.algorithm().key_type(),
			status: key.status(),
			public_jwk: key.public_jwk().clone(),
			generated_at: key.generated_at(),
			published_at: key.published_at(),
			activated_at: key.activated_at(),
			retired_at: key.retired_at(),
			expired_at: key.expired_at(),
			revoked_at: key.revoked_at(),
			discarded_at: key.discarded_at(),
		}
	}
}

/// Consultas sin bloqueo de filas (ADR-002): no mutan estado.
#[async_trait]
pub trait KeyQueries: Send + Sync {
	/// Todas las claves, de la más antigua a la más reciente (a igual
	/// instante, por `kid`).
	async fn list_keys(&self) -> Result<Vec<KeyView>, DomainError>;

	/// Eventos de auditoría, de más antiguo a más reciente (a igual instante,
	/// por orden de inserción).
	async fn list_audit_events(&self) -> Result<Vec<AuditEvent>, DomainError>;

	/// Material privado cifrado de alguna clave que aún lo conserve, con su
	/// `kid`, o `None` si no hay ninguna. Sirve para comprobar al arrancar
	/// que la clave maestra descifra lo guardado (FR-033). Es el texto
	/// cifrado, nunca en claro, y no sale del contexto.
	async fn private_material_sample(
		&self,
	) -> Result<Option<(Kid, EncryptedPrivateKey)>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn KeyQueries>();
	}
}
