//! Alcance transaccional de la copia central.

use async_trait::async_trait;

use super::{CorrelatedEventReader, DetectionWindowReader, ProcessedEvents};
use crate::audit_and_security::domain::{
	AccountClientRepository, AlertRepository, AuditEventRepository, CentralEventRepository,
	IpBlockRepository, PendingSetRepository, StreamRepository, WebhookDeliveryRepository,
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
	/// Streams SSF (US-012, US-013, US-021).
	fn streams(&mut self) -> &mut dyn StreamRepository;
	/// SETs pendientes de un stream (T-05); se generan en la misma
	/// transacción que la copia del evento que los origina.
	fn pending_sets(&mut self) -> &mut dyn PendingSetRepository;
	/// `client_id` guardados por cuenta al desactivarse o pasar a «en borrado»
	/// (FR-054, FR-080).
	fn account_clients(&mut self) -> &mut dyn AccountClientRepository;
	/// Eventos ya guardados, por clave de correlación de la carga.
	fn correlated_events(&mut self) -> &mut dyn CorrelatedEventReader;
	/// Auditoría propia de los hechos transaccionales (alerta creada, IP
	/// bloqueada, desbloqueada o expirada), en la misma transacción que el
	/// hecho (FR-068, BR-019).
	fn audit_events(&mut self) -> &mut dyn AuditEventRepository;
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
