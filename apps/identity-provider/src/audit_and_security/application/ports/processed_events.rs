//! Registro de idempotencia del suscriptor.

use async_trait::async_trait;

use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Eventos del outbox que un suscriptor ya procesó (ADR-004). Vive en el
/// esquema de este contexto y se escribe en la **misma transacción** que los
/// efectos del suscriptor.
#[async_trait]
pub trait ProcessedEvents: Send {
	/// Anota que `subscriber` procesa `event_id`. `true` si es la primera vez;
	/// `false` si ya estaba anotado (duplicado: no debe volver a aplicarse).
	async fn mark(
		&mut self,
		subscriber: &str,
		event_id: &EventId,
		at: Timestamp,
	) -> Result<bool, DomainError>;
}
