//! Destino de alertas por omisión: no hace nada.

use async_trait::async_trait;

use crate::audit_and_security::application::ports::AlertSink;
use crate::audit_and_security::domain::Alert;
use crate::shared_kernel::DomainError;

/// Hasta que T-03 conecte el bloqueo de IP y el webhook, las alertas solo se
/// guardan y se consultan (FR-022).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopAlertSink;

#[async_trait]
impl AlertSink for NoopAlertSink {
	async fn alert_raised(&self, _alert: &Alert) -> Result<(), DomainError> {
		Ok(())
	}
}
