//! Puerto de notificación de alertas nuevas.

use async_trait::async_trait;

use crate::audit_and_security::domain::Alert;
use crate::shared_kernel::DomainError;

/// Destino de las alertas recién creadas. Es el punto de enganche del
/// bloqueo de IP y del webhook (T-03, US-003 y US-007): este contexto solo
/// lo invoca, no implementa ninguna reacción.
///
/// Se invoca **después** de confirmar la transacción que guardó la copia y
/// la alerta, una vez por alerta creada. Un error del sumidero no deshace la
/// alerta ni la ingesta (la alerta queda disponible en la consulta,
/// FR-022): se registra y se sigue.
#[async_trait]
pub trait AlertSink: Send + Sync {
	async fn alert_raised(&self, alert: &Alert) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AlertSink>();
	}
}
