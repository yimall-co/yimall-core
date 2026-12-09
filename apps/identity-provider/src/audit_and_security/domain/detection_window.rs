//! Ventana de observación de una detección de umbral (FR-009, FR-011).

use super::InvalidValue;
use crate::shared_kernel::Timestamp;

/// Intervalo `[start, end]` UTC sobre el que se contaron los fallos. Ambos
/// extremos son inclusivos al contar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectionWindow {
	start: Timestamp,
	end: Timestamp,
}

impl DetectionWindow {
	/// La ventana deslizante de `secs` segundos que termina en `end`.
	pub fn ending_at(end: Timestamp, secs: i64) -> Self {
		Self {
			start: end.plus_secs(-secs),
			end,
		}
	}

	/// Rehidratación: el fin debe ser posterior al inicio.
	pub fn restore(start: Timestamp, end: Timestamp) -> Result<Self, InvalidValue> {
		if end.is_after(start) {
			Ok(Self { start, end })
		} else {
			Err(InvalidValue::new("window"))
		}
	}

	pub fn start(&self) -> Timestamp {
		self.start
	}

	pub fn end(&self) -> Timestamp {
		self.end
	}

	/// ¿Cae `at` dentro de la ventana, extremos incluidos?
	pub fn contains(&self, at: Timestamp) -> bool {
		!at.is_before(self.start) && !at.is_after(self.end)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ts(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	#[test]
	fn a_sliding_window_ends_now_and_starts_secs_before() {
		let window = DetectionWindow::ending_at(ts(10_000), 900);
		assert_eq!(window.start(), ts(9_100));
		assert_eq!(window.end(), ts(10_000));
	}

	#[test]
	fn both_ends_are_inside() {
		let window = DetectionWindow::ending_at(ts(10_000), 900);
		assert!(window.contains(ts(9_100)) && window.contains(ts(10_000)));
		assert!(!window.contains(ts(9_099)) && !window.contains(ts(10_001)));
	}

	#[test]
	fn restore_requires_an_end_after_the_start() {
		assert!(DetectionWindow::restore(ts(1), ts(2)).is_ok());
		assert!(DetectionWindow::restore(ts(2), ts(2)).is_err());
		assert!(DetectionWindow::restore(ts(3), ts(2)).is_err());
	}
}
