//! Puertos del webhook de alertas (FR-018 a FR-022, FR-074 a FR-076).

use async_trait::async_trait;

use crate::audit_and_security::domain::{AlertId, WebhookDelivery};
use crate::shared_kernel::{DomainError, Timestamp};

/// Por qué un intento no quedó confirmado. Nunca lleva la URL, el secreto ni
/// el cuerpo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookSendError {
	/// Respondió algo distinto de 2xx.
	Rejected,
	/// Sin respuesta en 10 segundos (FR-076).
	TimedOut,
	/// No se pudo conectar o enviar.
	Unreachable,
}

/// Envío HTTP externo del cuerpo de una alerta. El adaptador conoce la URL y
/// el secreto HMAC; firma `<timestamp>.<cuerpo>` (FR-019) y manda `POST` con
/// `X-Yimall-Timestamp` (FR-020). Solo un 2xx confirma (BR-021).
#[async_trait]
pub trait WebhookSender: Send + Sync {
	async fn send(&self, body: &str, timestamp: Timestamp) -> Result<(), WebhookSendError>;
}

/// Entregas pendientes, fuera de la transacción de la ingesta.
#[async_trait]
pub trait WebhookDeliveryStore: Send + Sync {
	/// Toma hasta `limit` entregas debidas en `now` (las más antiguas
	/// primero) y las **arrienda**: nadie más las toma hasta que venza el
	/// arrendamiento, así dos ejecutores no envían la misma alerta a la vez.
	async fn claim_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<WebhookDelivery>, DomainError>;

	/// Anota el resultado de un intento (intentos fallidos, siguiente
	/// intento, confirmación).
	async fn save_outcome(&self, delivery: &WebhookDelivery) -> Result<(), DomainError>;

	/// La entrega de una alerta, si el webhook estaba configurado al crearla.
	async fn find(&self, alert_id: &AlertId) -> Result<Option<WebhookDelivery>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn WebhookSender>();
		assert_send_sync::<dyn WebhookDeliveryStore>();
	}
}
