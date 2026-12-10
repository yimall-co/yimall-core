//! Puerto de escritura de la auditoría propia dentro de una transacción.

use async_trait::async_trait;

use super::AuditEvent;
use crate::shared_kernel::DomainError;

/// Alta de eventos de auditoría **dentro de la transacción del hecho** (una
/// alerta, un bloqueo): o quedan el hecho y su auditoría, o ninguno. Solo
/// inserta: la auditoría es inmutable e indefinida (BR-019, NFR-007).
#[async_trait]
pub trait AuditEventRepository: Send {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError>;
}
