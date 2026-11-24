//! Límite de registros por dirección IP (BR-005).

use crate::shared_kernel::{DomainError, Timestamp};

/// Servicio de dominio puro: decide si una IP puede completar otro registro
/// según los instantes de sus registros ya completados.
///
/// No conoce IPs ni almacenamiento: recibe los instantes ya filtrados por
/// IP desde el puerto `RegistrationAttemptLog`. Cuenta por igual los
/// registros abiertos y los hechos con token (FR-054, BR-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistrationRateLimit {
	max: u32,
	window_secs: i64,
}

impl RegistrationRateLimit {
	pub fn new(max: u32, window_secs: i64) -> Self {
		Self { max, window_secs }
	}

	pub fn max(&self) -> u32 {
		self.max
	}

	pub fn window_secs(&self) -> i64 {
		self.window_secs
	}

	/// `Ok` si la IP puede completar otro registro en `now`; si no,
	/// `DomainError::RateLimited` (FR-053).
	///
	/// Un registro completado en `t` cuenta mientras `now < t + window`: al
	/// cumplirse exactamente la ventana deja de contar. D-9 (OQ-024):
	/// `retry_after_secs` son los segundos hasta que el conteo vuelva a
	/// quedar por debajo del máximo (con el máximo exacto, hasta que el
	/// registro más antiguo de la ventana deje de contar), con mínimo 1.
	pub fn check(&self, completed_at: &[Timestamp], now: Timestamp) -> Result<(), DomainError> {
		let mut in_window: Vec<Timestamp> = completed_at
			.iter()
			.copied()
			.filter(|completed| now.is_before(completed.plus_secs(self.window_secs)))
			.collect();
		let max = usize::try_from(self.max).unwrap_or(usize::MAX);
		if in_window.len() < max {
			return Ok(());
		}
		in_window.sort();
		let retry_after_secs = in_window
			.get(in_window.len() - max)
			.map_or(self.window_secs, |blocking| {
				now.secs_until(blocking.plus_secs(self.window_secs))
			})
			.max(1);
		Err(DomainError::RateLimited {
			retry_after_secs: u64::try_from(retry_after_secs).unwrap_or(1),
		})
	}
}

impl Default for RegistrationRateLimit {
	/// 5 registros por hora y dirección IP (BR-005).
	fn default() -> Self {
		Self::new(5, 3600)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::ts;
	use crate::shared_kernel::DomainError;

	const MIN: i64 = 60;
	const BASE: i64 = 1_000_000;

	/// Instante a `minutes` minutos de `BASE` (10:00 en las historias).
	fn at(minutes: i64) -> crate::shared_kernel::Timestamp {
		ts(BASE + minutes * MIN)
	}

	fn five_between_10_00_and_10_40() -> Vec<crate::shared_kernel::Timestamp> {
		vec![at(0), at(10), at(20), at(30), at(40)]
	}

	fn retry_after(result: Result<(), DomainError>) -> u64 {
		match result {
			Err(DomainError::RateLimited { retry_after_secs }) => retry_after_secs,
			other => panic!("se esperaba RateLimited, llegó {other:?}"),
		}
	}

	#[test]
	fn the_default_limit_is_five_per_hour() {
		let limit = RegistrationRateLimit::default();
		assert_eq!(limit.max(), 5);
		assert_eq!(limit.window_secs(), 3600);
	}

	// FR-053 / BR-005: el quinto registro se acepta
	#[test]
	fn fr053_the_fifth_registration_in_an_hour_is_accepted() {
		let limit = RegistrationRateLimit::default();
		assert!(limit.check(&[], at(45)).is_ok());
		assert!(
			limit
				.check(&[at(0), at(10), at(20), at(30)], at(45))
				.is_ok()
		);
	}

	// FR-053 / BR-005: el sexto se rechaza; Retry-After hasta que el más
	// antiguo salga de la ventana (D-9)
	#[test]
	fn fr053_d9_the_sixth_registration_is_limited_until_the_oldest_leaves_the_window() {
		let limit = RegistrationRateLimit::default();
		// El más antiguo (10:00) deja de contar a las 11:00; ahora son las 10:45.
		let secs = retry_after(limit.check(&five_between_10_00_and_10_40(), at(45)));
		assert_eq!(secs, 15 * 60);
	}

	// FR-054: abiertos y con token cuentan por igual (la lista no los distingue)
	#[test]
	fn fr054_open_and_token_registrations_count_alike() {
		let limit = RegistrationRateLimit::default();
		// 3 abiertos + 2 con token entre 10:00 y 10:40: el límite se aplica igual.
		let completed = vec![at(0), at(10), at(20), at(30), at(40)];
		assert!(limit.check(&completed, at(45)).is_err());
	}

	// FR-053: los registros con más de una hora dejan de contar
	#[test]
	fn fr053_registrations_older_than_the_window_stop_counting() {
		let limit = RegistrationRateLimit::default();
		assert!(limit.check(&five_between_10_00_and_10_40(), at(65)).is_ok());
	}

	// FR-053 (frontera): al cumplir exactamente la hora, deja de contar
	#[test]
	fn fr053_a_registration_exactly_one_hour_old_no_longer_counts() {
		let limit = RegistrationRateLimit::default();
		let completed = five_between_10_00_and_10_40();
		assert!(limit.check(&completed, at(60)).is_ok());
		// Un segundo antes todavía cuenta y faltan exactamente 1 s (mínimo 1).
		let just_before = ts(BASE + 3600 - 1);
		assert_eq!(retry_after(limit.check(&completed, just_before)), 1);
	}

	// D-9: el valor mínimo de Retry-After es 1
	#[test]
	fn d9_retry_after_is_never_zero() {
		let limit = RegistrationRateLimit::new(1, 3600);
		for offset in [0, 1, 3599] {
			let secs = retry_after(limit.check(&[ts(BASE)], ts(BASE + offset)));
			assert!(secs >= 1, "offset {offset}: {secs}");
		}
	}

	// D-9: no importa el orden en que lleguen los instantes
	#[test]
	fn d9_the_input_order_does_not_matter() {
		let limit = RegistrationRateLimit::default();
		let shuffled = vec![at(30), at(0), at(40), at(10), at(20)];
		assert_eq!(retry_after(limit.check(&shuffled, at(45))), 15 * 60);
	}

	// D-9 (generalización): con más registros que el máximo, Retry-After es
	// hasta que el conteo baje del máximo, no solo hasta el más antiguo
	#[test]
	fn d9_with_more_than_the_maximum_in_window_it_waits_until_one_slot_frees_up() {
		let limit = RegistrationRateLimit::new(2, 3600);
		// Tres en ventana: hay que esperar a que salgan los dos más antiguos.
		let completed = [ts(BASE), ts(BASE + 10), ts(BASE + 20)];
		let secs = retry_after(limit.check(&completed, ts(BASE + 100)));
		assert_eq!(secs, 3600 + 10 - 100);
	}

	#[test]
	fn the_limit_is_configurable() {
		let limit = RegistrationRateLimit::new(2, 60);
		assert!(limit.check(&[ts(0)], ts(10)).is_ok());
		assert_eq!(retry_after(limit.check(&[ts(0), ts(5)], ts(10))), 50);
	}

	#[test]
	fn a_zero_maximum_always_limits_for_a_full_window() {
		let limit = RegistrationRateLimit::new(0, 60);
		assert_eq!(retry_after(limit.check(&[], ts(10))), 60);
	}
}
