//! ACL hacia `client-registry`: ¿puede este cliente tener stream? (BR-012,
//! FR-037, FR-083).

use async_trait::async_trait;
use thiserror::Error;

use crate::audit_and_security::domain::ClientId;

/// Por qué el cliente no puede usar la API de streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EligibilityError {
	/// No es confidencial, no está activo o su nivel no es `propio` ni
	/// `tercero`: 403 `forbidden`.
	#[error("el cliente no es elegible")]
	Ineligible,
	/// `client-registry` no respondió a tiempo (2 s): 503; falla cerrado.
	#[error("la dependencia de elegibilidad no está disponible")]
	Unavailable,
}

/// Consulta síncrona a `client-registry`, por identificador tipado (ACL).
/// Elegibles: clientes **confidenciales en estado activo**, de nivel `propio`
/// o `tercero` (BR-012).
#[async_trait]
pub trait ClientEligibility: Send + Sync {
	async fn check(&self, client_id: &ClientId) -> Result<(), EligibilityError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn ClientEligibility>();
	}
}
