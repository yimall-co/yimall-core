//! Puerto de lectura de streams (CQRS-lite): sin bloqueo de filas.

use async_trait::async_trait;

use crate::audit_and_security::domain::{ClientId, Stream};
use crate::shared_kernel::DomainError;

#[async_trait]
pub trait StreamQueries: Send + Sync {
	/// El stream del cliente, si lo tiene (FR-040, FR-043, FR-047).
	async fn find(&self, client_id: &ClientId) -> Result<Option<Stream>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn StreamQueries>();
	}
}
