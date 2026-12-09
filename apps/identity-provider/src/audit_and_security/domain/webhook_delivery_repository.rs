//! Puerto de escritura de las entregas al webhook.

use async_trait::async_trait;

use super::WebhookDelivery;
use crate::shared_kernel::DomainError;

/// Alta de la entrega pendiente **dentro de la transacción que crea la
/// alerta** (entrega fiable: o quedan alerta y entrega, o ninguna).
#[async_trait]
pub trait WebhookDeliveryRepository: Send {
	async fn insert(&mut self, delivery: &WebhookDelivery) -> Result<(), DomainError>;
}
