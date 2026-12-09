//! Puerto de escritura de la auditoría (vive en el dominio).

use async_trait::async_trait;

use super::AuditEvent;
use crate::shared_kernel::DomainError;

/// Registro de auditoría **append-only**: el puerto solo permite añadir, así
/// que los eventos se conservan indefinidamente (BR-010). Se invoca dentro
/// de la transacción del cambio (`UnitOfWork`): un fallo al confirmar no
/// deja eventos ni cambios (FR-037, US-013).
#[async_trait]
pub trait AuditLog: Send + Sync {
	async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AuditLog>();
	}
}
