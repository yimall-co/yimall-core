//! Entrega de una alerta al webhook del operador (FR-018, FR-021, FR-022).

use super::{AlertId, InvalidValue};
use crate::shared_kernel::Timestamp;

/// Espera máxima por intento (FR-076): 10 segundos.
pub const WEBHOOK_TIMEOUT_SECS: u64 = 10;
/// Tope del intervalo entre reintentos (FR-021): 5 minutos.
pub const WEBHOOK_MAX_BACKOFF_SECS: i64 = 300;
/// Arrendamiento de una entrega tomada por un ejecutor: si éste muere sin
/// anotar el resultado, otro la retoma pasado este tiempo (entrega al menos
/// una vez). Mayor que [`WEBHOOK_TIMEOUT_SECS`].
pub const WEBHOOK_LEASE_SECS: i64 = 30;

/// Intervalo antes del siguiente intento tras `failed_attempts` intentos
/// fallidos: 1 s, 2 s, 4 s… duplicando hasta 5 minutos (FR-021).
pub fn retry_delay_secs(failed_attempts: u32) -> i64 {
	// 2^9 = 512 ya supera el tope: un desplazamiento mayor solo desbordaría.
	let shift = failed_attempts.saturating_sub(1).min(9);
	(1_i64 << shift).min(WEBHOOK_MAX_BACKOFF_SECS)
}

/// Estado persistido de una entrega, para rehidratarla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookDeliverySnapshot {
	pub alert_id: AlertId,
	pub body: String,
	pub created_at: Timestamp,
	pub failed_attempts: u32,
	pub next_attempt_at: Timestamp,
	pub delivered_at: Option<Timestamp>,
}

/// Una entrega por alerta. El cuerpo se fija al crearla y no cambia entre
/// reintentos (lo que cambia es el instante firmado de cada intento). La
/// alerta nunca depende del resultado de la entrega (FR-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookDelivery {
	alert_id: AlertId,
	body: String,
	created_at: Timestamp,
	failed_attempts: u32,
	next_attempt_at: Timestamp,
	delivered_at: Option<Timestamp>,
}

impl WebhookDelivery {
	/// Entrega pendiente: el primer intento ya es debido.
	pub fn pending(alert_id: AlertId, body: String, now: Timestamp) -> Result<Self, InvalidValue> {
		if body.is_empty() {
			return Err(InvalidValue::new("webhook_body"));
		}
		Ok(Self {
			alert_id,
			body,
			created_at: now,
			failed_attempts: 0,
			next_attempt_at: now,
			delivered_at: None,
		})
	}

	pub fn restore(snapshot: WebhookDeliverySnapshot) -> Result<Self, InvalidValue> {
		if snapshot.body.is_empty() {
			return Err(InvalidValue::new("webhook_body"));
		}
		Ok(Self {
			alert_id: snapshot.alert_id,
			body: snapshot.body,
			created_at: snapshot.created_at,
			failed_attempts: snapshot.failed_attempts,
			next_attempt_at: snapshot.next_attempt_at,
			delivered_at: snapshot.delivered_at,
		})
	}

	/// ¿Toca intentarla en `now`? Pendiente y con su instante cumplido.
	pub fn is_due(&self, now: Timestamp) -> bool {
		self.delivered_at.is_none() && !now.is_before(self.next_attempt_at)
	}

	/// El webhook respondió 2xx (FR-021): no se reintenta más.
	pub fn confirm(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if self.delivered_at.is_some() {
			return Err(InvalidValue::new("webhook_delivery"));
		}
		self.delivered_at = Some(now);
		Ok(())
	}

	/// Un intento no confirmado en `now` (respuesta no 2xx, error o 10 s sin
	/// respuesta): reprograma el siguiente (FR-021, FR-076).
	pub fn record_failure(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if self.delivered_at.is_some() {
			return Err(InvalidValue::new("webhook_delivery"));
		}
		self.failed_attempts = self.failed_attempts.saturating_add(1);
		self.next_attempt_at = now.plus_secs(retry_delay_secs(self.failed_attempts));
		Ok(())
	}

	pub fn alert_id(&self) -> &AlertId {
		&self.alert_id
	}

	/// Cuerpo JSON exacto que se envía y se firma.
	pub fn body(&self) -> &str {
		&self.body
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}

	pub fn failed_attempts(&self) -> u32 {
		self.failed_attempts
	}

	pub fn next_attempt_at(&self) -> Timestamp {
		self.next_attempt_at
	}

	pub fn delivered_at(&self) -> Option<Timestamp> {
		self.delivered_at
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ts(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	fn delivery() -> WebhookDelivery {
		WebhookDelivery::pending(
			AlertId::parse("00000000-0000-4000-8000-0000000000a1").unwrap(),
			r#"{"id":"x"}"#.to_owned(),
			ts(1_000),
		)
		.unwrap()
	}

	// FR-021: 1 s, 2 s, 4 s… y tope de 5 minutos
	#[test]
	fn the_retry_delay_doubles_from_one_second_up_to_five_minutes() {
		let delays: Vec<i64> = (1..=12).map(retry_delay_secs).collect();
		assert_eq!(
			delays,
			vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300]
		);
		// sin desbordar con muchísimos intentos
		assert_eq!(retry_delay_secs(u32::MAX), 300);
		assert_eq!(retry_delay_secs(0), 1);
	}

	#[test]
	fn a_new_delivery_is_due_immediately_and_not_delivered() {
		let delivery = delivery();
		assert!(delivery.is_due(ts(1_000)));
		assert_eq!(delivery.failed_attempts(), 0);
		assert!(delivery.delivered_at().is_none());
	}

	// FR-021: sin límite de intentos; cada fallo reprograma
	#[test]
	fn each_failure_reschedules_with_the_next_interval() {
		let mut delivery = delivery();
		let mut now = 1_000;
		for expected in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300] {
			delivery.record_failure(ts(now)).unwrap();
			assert_eq!(delivery.next_attempt_at(), ts(now + expected));
			assert!(!delivery.is_due(ts(now + expected - 1)));
			assert!(delivery.is_due(ts(now + expected)));
			now += expected;
		}
		assert_eq!(delivery.failed_attempts(), 11);
	}

	// FR-021: confirmada no se reintenta ni se vuelve a anotar
	#[test]
	fn a_confirmed_delivery_is_never_due_again() {
		let mut delivery = delivery();
		delivery.confirm(ts(1_005)).unwrap();
		assert_eq!(delivery.delivered_at(), Some(ts(1_005)));
		assert!(!delivery.is_due(ts(9_999_999)));
		assert!(delivery.confirm(ts(1_006)).is_err());
		assert!(delivery.record_failure(ts(1_006)).is_err());
	}

	#[test]
	fn an_empty_body_is_rejected() {
		let id = AlertId::parse("00000000-0000-4000-8000-0000000000a1").unwrap();
		assert!(WebhookDelivery::pending(id, String::new(), ts(1)).is_err());
	}

	#[test]
	fn the_lease_outlasts_the_attempt_timeout() {
		assert!(WEBHOOK_LEASE_SECS > i64::try_from(WEBHOOK_TIMEOUT_SECS).unwrap());
	}
}
