//! Lectura del material privado **cifrado** para firmar y descifrar.
//!
//! Es un puerto de consulta (CQRS-lite): sentencias sueltas, sin transacción
//! ni `FOR UPDATE` (ADR-002). Devuelve el texto cifrado, nunca en claro; solo
//! los casos de uso de firma y descifrado lo usan, y no sale del contexto
//! (FR-032).

use async_trait::async_trait;

use crate::key_management::domain::{Algorithm, EncryptedPrivateKey, KeyStatus, Kid};
use crate::shared_kernel::DomainError;

/// Material cifrado de una clave que aún lo conserva, con lo necesario para
/// decidir si se puede usar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKeyMaterial {
	pub kid: Kid,
	pub algorithm: Algorithm,
	pub status: KeyStatus,
	pub encrypted: EncryptedPrivateKey,
}

#[async_trait]
pub trait KeyMaterialQueries: Send + Sync {
	/// La clave activa de un algoritmo y su material cifrado, o `None` si no
	/// hay ninguna activa (o ya no conserva el material).
	async fn active_material(
		&self,
		algorithm: Algorithm,
	) -> Result<Option<StoredKeyMaterial>, DomainError>;

	/// El material cifrado de la clave con ese `kid` en cualquier estado que
	/// lo conserve (siguiente, activa o retirada), o `None`.
	async fn material_by_kid(&self, kid: &Kid) -> Result<Option<StoredKeyMaterial>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn KeyMaterialQueries>();
	}
}
