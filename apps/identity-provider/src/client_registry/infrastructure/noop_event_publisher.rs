//! Publicador de eventos que no hace nada.

use crate::client_registry::application::ports::{DomainEvent, EventPublisher};

/// Descarta los eventos. La auditoría ya quedó guardada dentro de la
/// transacción (FR-087); mientras no exista un consumidor de eventos (otro
/// bounded context) publicar no tiene destinatario y guardarlos en memoria
/// crecería sin límite.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopEventPublisher;

impl EventPublisher for NoopEventPublisher {
	fn publish(&self, _events: &[DomainEvent]) {}
}
