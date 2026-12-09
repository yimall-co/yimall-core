//! Alcance transaccional de la copia central.

use async_trait::async_trait;

use super::{DetectionWindowReader, ProcessedEvents};
use crate::audit_and_security::domain::{
	AlertRepository, CentralEventRepository, IpBlockRepository, WebhookDeliveryRepository,
};
use crate::shared_kernel::DomainError;

/// Abre transacciones. `Send + Sync` para compartirse entre hilos e
/// instancias.
///
/// Una transacción cubre la copia del evento, su registro de idempotencia y
/// las alertas que la detección derive de él, su bloqueo de IP y su entrega
/// pendiente al webhook: o queda todo o nada (ADR-004).
#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// Una transacción abierta. Soltarla sin `commit` descarta todo lo escrito.
#[async_trait]
pub trait Transaction: Send {
	fn central_events(&mut self) -> &mut dyn CentralEventRepository;
	fn processed_events(&mut self) -> &mut dyn ProcessedEvents;
	fn alerts(&mut self) -> &mut dyn AlertRepository;
	/// Bloqueos de IP: el de «una IP, muchas cuentas» se crea o reinicia en
	/// la misma transacción que la alerta (FR-023, FR-082).
	fn ip_blocks(&mut self) -> &mut dyn IpBlockRepository;
	/// Entrega pendiente al webhook, en la misma transacción que la alerta.
	fn webhook_deliveries(&mut self) -> &mut dyn WebhookDeliveryRepository;
	/// Lectura de ventanas que ve lo escrito en esta transacción.
	fn detection_window(&mut self) -> &mut dyn DetectionWindowReader;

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
