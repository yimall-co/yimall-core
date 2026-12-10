//! ACL de pertenencia: ¿con qué clientes tiene relación un usuario? (BR-015,
//! FR-053, FR-056, FR-057).

use async_trait::async_trait;
use thiserror::Error;

use crate::audit_and_security::domain::{ClientId, Subject};

/// La consulta de pertenencia no respondió.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("la consulta de pertenencia no está disponible")]
pub struct MembershipError;

/// Consulta síncrona «al emitir»: los `client_id` con una concesión en
/// `consent-and-grants` o con tokens activos de `authorization` para el
/// `sub`. Por identificador tipado; la respuesta se traduce a tipos propios.
#[async_trait]
pub trait ClientMembershipQuery: Send + Sync {
	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, MembershipError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn ClientMembershipQuery>();
	}
}
