//! Alcance transaccional de las claves y su auditoría.

use async_trait::async_trait;

use crate::key_management::domain::{AuditLog, KeyRepository};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// Abre transacciones. Es `Send + Sync` para compartirse entre hilos y
/// entre instancias del servicio.
///
/// Una transacción cubre la clave, su auditoría y su *outbox*: el evento de auditoría se
/// guarda en la misma transacción que el cambio (FR-037, US-013), y un fallo
/// al confirmar no deja ninguno de los dos.
#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// Una transacción abierta. Soltarla sin `commit` descarta todo lo escrito.
#[async_trait]
pub trait Transaction: Send {
	fn keys(&mut self) -> &mut dyn KeyRepository;
	fn audit(&mut self) -> &mut dyn AuditLog;
	/// *Outbox* del contexto (ADR-004): se escribe en esta misma transacción,
	/// junto con la clave y su auditoría; se confirma o descarta con ellas.
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// Confirma todo lo escrito de forma atómica. Si falla (p. ej.
	/// `DomainError::Unavailable`), no se guarda nada.
	async fn commit(self: Box<Self>) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn UnitOfWork>();
		fn takes_tx(_: Box<dyn Transaction + '_>) {}
		let _ = takes_tx;
	}
}
