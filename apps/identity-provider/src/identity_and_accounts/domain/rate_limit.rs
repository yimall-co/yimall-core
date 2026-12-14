//! Política de ventanas deslizantes: 10 autorregistros por hora y por IP
//! (BR-007, FR-012) y 3 envíos de código cada 15 minutos por correo (BR-004,
//! FR-008). Función pura: los repositorios cuentan, el dominio decide.

use crate::shared_kernel::Timestamp;

pub const MAX_REGISTRATIONS_PER_IP: u32 = 10;
pub const IP_WINDOW_SECS: i64 = 3_600;
pub const MAX_SENDS_PER_EMAIL: u32 = 3;
pub const SEND_WINDOW_SECS: i64 = 900;

/// Uso de una ventana: cuántos eventos caen dentro y el más antiguo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowUsage {
	pub count: u32,
	pub oldest: Option<Timestamp>,
}

impl WindowUsage {
	pub const EMPTY: Self = Self {
		count: 0,
		oldest: None,
	};
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitDecision {
	Allowed,
	/// Se alcanzó el máximo; la ventana libera un hueco en `retry_after_secs`.
	Limited {
		retry_after_secs: u64,
	},
}

/// Inicio de la ventana que termina en `now`: cuentan los eventos
/// **posteriores** a este instante.
pub fn window_start(now: Timestamp, window_secs: i64) -> Timestamp {
	now.plus_secs(-window_secs)
}

pub fn evaluate(usage: WindowUsage, max: u32, window_secs: i64, now: Timestamp) -> LimitDecision {
	if usage.count < max {
		return LimitDecision::Allowed;
	}
	let frees_at = usage.oldest.map_or(window_secs, |oldest| {
		now.secs_until(oldest.plus_secs(window_secs))
	});
	LimitDecision::Limited {
		retry_after_secs: u64::try_from(frees_at.max(1)).unwrap_or(1),
	}
}

pub fn evaluate_ip(usage: WindowUsage, now: Timestamp) -> LimitDecision {
	evaluate(usage, MAX_REGISTRATIONS_PER_IP, IP_WINDOW_SECS, now)
}

pub fn evaluate_sends(usage: WindowUsage, now: Timestamp) -> LimitDecision {
	evaluate(usage, MAX_SENDS_PER_EMAIL, SEND_WINDOW_SECS, now)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn at(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	fn usage(count: u32, oldest: i64) -> WindowUsage {
		WindowUsage {
			count,
			oldest: Some(at(oldest)),
		}
	}

	// US-003: 10 permitidos, el 11.º se rechaza
	#[test]
	fn the_ip_limit_allows_ten_and_rejects_the_eleventh() {
		assert_eq!(evaluate_ip(usage(9, 0), at(100)), LimitDecision::Allowed);
		assert_eq!(
			evaluate_ip(usage(10, 0), at(100)),
			LimitDecision::Limited {
				retry_after_secs: 3_500
			}
		);
	}

	// US-002: 3 envíos permitidos por ventana, el 4.º no
	#[test]
	fn the_send_limit_allows_three_per_fifteen_minutes() {
		assert_eq!(evaluate_sends(usage(2, 0), at(10)), LimitDecision::Allowed);
		assert_eq!(
			evaluate_sends(usage(3, 0), at(660)),
			LimitDecision::Limited {
				retry_after_secs: 240
			}
		);
	}

	#[test]
	fn retry_after_is_at_least_one_second() {
		assert_eq!(
			evaluate(usage(1, 0), 1, 10, at(10)),
			LimitDecision::Limited {
				retry_after_secs: 1
			}
		);
		assert_eq!(
			evaluate(usage(1, 0), 1, 10, at(500)),
			LimitDecision::Limited {
				retry_after_secs: 1
			}
		);
	}

	#[test]
	fn the_window_starts_one_window_before_now() {
		assert_eq!(window_start(at(5_000), IP_WINDOW_SECS), at(1_400));
		assert_eq!(window_start(at(5_000), SEND_WINDOW_SECS), at(4_100));
	}
}
