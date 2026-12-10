//! Puerto de emisión de SETs desde la API de streams. Lo implementa
//! [`IssueSets`](crate::audit_and_security::application::IssueSets) (T-05):
//! formato, firma RS256 con la clave de `key-management` y SETs pendientes.

use async_trait::async_trait;

use crate::audit_and_security::domain::Stream;
use crate::shared_kernel::DomainError;

/// Emite SETs hacia un stream.
#[async_trait]
pub trait SetIssuer: Send + Sync {
	/// FR-045: genera el SET de verificación con el `state` pedido y lo
	/// entrega por el stream del cliente (push o poll). Un error es de
	/// almacenamiento o de firma y no se detalla hacia fuera.
	async fn issue_verification(&self, stream: &Stream, state: &str) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn SetIssuer>();
	}
}
