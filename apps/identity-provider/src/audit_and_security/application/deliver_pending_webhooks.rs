//! Ejecutor de las entregas pendientes al webhook (US-007, FR-018 a FR-022,
//! FR-076).
//!
//! El envío HTTP es externo y **nunca** ocurre dentro de la transacción de la
//! ingesta: ésta solo deja la entrega pendiente. Este caso de uso la toma,
//! la envía y anota el resultado. Quien arranque el proceso (T-07) lo invoca
//! periódicamente; aquí no hay temporizador, así que se prueba de forma
//! determinista con un reloj manual.

use std::sync::Arc;

use super::ports::{Clock, WebhookDeliveryStore, WebhookSender};
use crate::shared_kernel::DomainError;

/// Resultado de una pasada.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeliveryReport {
	/// Entregas tomadas e intentadas.
	pub attempted: u32,
	/// Confirmadas con 2xx.
	pub confirmed: u32,
	/// No confirmadas: se reprograman (FR-021).
	pub failed: u32,
	/// Intentos cuyo resultado no se pudo anotar; se retoman al vencer su
	/// arrendamiento.
	pub unrecorded: u32,
}

pub struct DeliverPendingWebhooks {
	store: Arc<dyn WebhookDeliveryStore>,
	sender: Arc<dyn WebhookSender>,
	clock: Arc<dyn Clock>,
}

impl DeliverPendingWebhooks {
	pub fn new(
		store: Arc<dyn WebhookDeliveryStore>,
		sender: Arc<dyn WebhookSender>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			store,
			sender,
			clock,
		}
	}

	/// Una pasada: intenta hasta `limit` entregas debidas ahora. El instante
	/// firmado de cada intento (`X-Yimall-Timestamp`) es el del reloj al
	/// enviarlo (FR-020) y de él se cuenta el siguiente intervalo.
	pub async fn run_once(&self, limit: u32) -> Result<DeliveryReport, DomainError> {
		let claimed = self.store.claim_due(self.clock.now(), limit).await?;
		let mut report = DeliveryReport::default();
		for mut delivery in claimed {
			let attempt_at = self.clock.now();
			let outcome = self.sender.send(delivery.body(), attempt_at).await;
			report.attempted += 1;
			let recorded = if outcome.is_ok() {
				report.confirmed += 1;
				delivery.confirm(attempt_at)
			} else {
				report.failed += 1;
				delivery.record_failure(attempt_at)
			};
			// Un fallo al anotar no se propaga: el arrendamiento vence y
			// otra pasada la retoma (al menos una vez).
			if recorded.is_err() || self.store.save_outcome(&delivery).await.is_err() {
				report.unrecorded += 1;
				eprintln!(
					"audit-and-security: no se pudo anotar el resultado de un envío al webhook"
				);
			}
		}
		Ok(report)
	}
}
