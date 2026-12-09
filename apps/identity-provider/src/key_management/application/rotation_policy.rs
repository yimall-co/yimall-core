//! Plazos fijos de la rotación (SPEC, sección 11). Viven en la capa de
//! aplicación: el agregado `Key` no conoce plazos, solo valida transiciones.
//! Son constantes de código, no configuración (decisión 6).

use std::time::Duration;

use crate::shared_kernel::Timestamp;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Sondeo del programador (decisión 6): cada 60 s por instancia.
pub const POLL_INTERVAL: Duration = Duration::from_secs(60);

/// Vida de una clave activa: 90 días como activa (BR-005).
pub const ROTATION_PERIOD_SECS: i64 = 90 * DAY;

/// La siguiente se publica 24 horas antes de activarse (FR-006, BR-005).
pub const PRE_PUBLICATION_SECS: i64 = 24 * HOUR;

/// Vida máxima de token (15 min, BR-008 de `authorization`) más 24 horas:
/// lo que una clave de firma o de cifrado permanece retirada (FR-009,
/// FR-010, BR-006).
pub const RETIRED_LIFETIME_SECS: i64 = 24 * HOUR + 15 * MINUTE;

/// Límite de la clave activa sin rotar: 90 días más 7 (FR-012, BR-007).
pub const ACTIVE_LIMIT_SECS: i64 = 97 * DAY;

/// Espera mínima y máxima entre reintentos de una rotación fallida
/// (FR-011, BR-007).
pub const BACKOFF_MIN_SECS: i64 = MINUTE;
pub const BACKOFF_MAX_SECS: i64 = HOUR;

/// Espera hasta el siguiente intento tras el fallo número `failures`
/// (1 = primer fallo): 1 min, 2, 4… con tope de 1 hora (FR-011).
pub fn backoff_secs(failures: u32) -> i64 {
	let doublings = failures.saturating_sub(1).min(16);
	BACKOFF_MIN_SECS
		.saturating_mul(1_i64 << doublings)
		.min(BACKOFF_MAX_SECS)
}

/// Instante en que la clave activa desde `activated_at` debe tener su
/// siguiente publicada (FR-006): faltan 24 horas para los 90 días.
pub fn pre_publication_due(activated_at: Timestamp) -> Timestamp {
	activated_at.plus_secs(ROTATION_PERIOD_SECS - PRE_PUBLICATION_SECS)
}

/// Instante en que la siguiente publicada en `published_at` puede
/// activarse (FR-007, FR-015): 24 horas después.
pub fn activation_due(published_at: Timestamp) -> Timestamp {
	published_at.plus_secs(PRE_PUBLICATION_SECS)
}

/// Instante en que la activa desde `activated_at` pasa a retirada por
/// límite (FR-012).
pub fn limit_due(activated_at: Timestamp) -> Timestamp {
	activated_at.plus_secs(ACTIVE_LIMIT_SECS)
}

/// Instante en que la retirada en `retired_at` expira (FR-009, FR-010).
pub fn expiry_due(retired_at: Timestamp) -> Timestamp {
	retired_at.plus_secs(RETIRED_LIFETIME_SECS)
}

#[cfg(test)]
mod tests {
	use super::*;

	// SPEC §11 / US-006: plazos exactos
	#[test]
	fn the_deadlines_are_the_ones_in_the_spec() {
		assert_eq!(ROTATION_PERIOD_SECS, 90 * 86_400);
		assert_eq!(PRE_PUBLICATION_SECS, 86_400);
		assert_eq!(RETIRED_LIFETIME_SECS, 24 * 3_600 + 15 * 60);
		assert_eq!(ACTIVE_LIMIT_SECS, 97 * 86_400);
		assert_eq!(POLL_INTERVAL, Duration::from_secs(60));
		let t0 = Timestamp::from_epoch_secs(1_000_000);
		assert_eq!(
			pre_publication_due(t0).epoch_secs(),
			1_000_000 + 89 * 86_400
		);
		assert_eq!(activation_due(t0).epoch_secs(), 1_000_000 + 86_400);
		assert_eq!(limit_due(t0).epoch_secs(), 1_000_000 + 97 * 86_400);
		assert_eq!(expiry_due(t0).epoch_secs(), 1_000_000 + 87_300);
	}

	// FR-011 / US-007: espera exponencial de 1 minuto a 1 hora
	#[test]
	fn the_backoff_doubles_from_one_minute_up_to_one_hour() {
		let waits: Vec<i64> = (1..=9).map(backoff_secs).collect();
		assert_eq!(waits, [60, 120, 240, 480, 960, 1_920, 3_600, 3_600, 3_600]);
		assert_eq!(backoff_secs(0), 60);
		assert_eq!(backoff_secs(10), 3_600);
		assert_eq!(backoff_secs(u32::MAX), 3_600);
	}
}
