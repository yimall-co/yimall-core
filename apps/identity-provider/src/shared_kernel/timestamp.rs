//! Instante en segundos desde la época Unix (UTC).

/// Instante inmutable con resolución de segundos.
///
/// Los instantes se obtienen de un puerto `Clock` en la capa de aplicación;
/// el dominio nunca lee el reloj del sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
	pub fn from_epoch_secs(secs: i64) -> Self {
		Self(secs)
	}

	pub fn epoch_secs(&self) -> i64 {
		self.0
	}

	/// Nuevo instante desplazado `secs` segundos (puede ser negativo).
	/// Satura en los extremos de `i64` en lugar de desbordar.
	pub fn plus_secs(&self, secs: i64) -> Self {
		Self(self.0.saturating_add(secs))
	}

	pub fn is_before(&self, other: Self) -> bool {
		self.0 < other.0
	}

	pub fn is_after(&self, other: Self) -> bool {
		self.0 > other.0
	}

	/// Segundos con signo desde `self` hasta `other` (negativo si `other`
	/// es anterior). Satura en los extremos de `i64`.
	pub fn secs_until(&self, other: Self) -> i64 {
		other.0.saturating_sub(self.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn exposes_the_epoch_seconds_it_was_built_with() {
		assert_eq!(
			Timestamp::from_epoch_secs(1_700_000_000).epoch_secs(),
			1_700_000_000
		);
	}

	#[test]
	fn plus_secs_returns_a_new_instant_and_leaves_the_original() {
		let start = Timestamp::from_epoch_secs(100);
		let later = start.plus_secs(86_400);
		assert_eq!(later.epoch_secs(), 86_500);
		assert_eq!(start.epoch_secs(), 100);
	}

	#[test]
	fn plus_secs_accepts_negative_offsets() {
		assert_eq!(
			Timestamp::from_epoch_secs(100).plus_secs(-40).epoch_secs(),
			60
		);
	}

	#[test]
	fn plus_secs_saturates_instead_of_overflowing() {
		let max = Timestamp::from_epoch_secs(i64::MAX);
		assert_eq!(max.plus_secs(1), max);
		let min = Timestamp::from_epoch_secs(i64::MIN);
		assert_eq!(min.plus_secs(-1), min);
	}

	#[test]
	fn compares_chronologically() {
		let a = Timestamp::from_epoch_secs(10);
		let b = Timestamp::from_epoch_secs(20);
		assert!(a < b);
		assert!(a.is_before(b));
		assert!(b.is_after(a));
		assert!(!a.is_after(a));
		assert!(!a.is_before(a));
		assert_eq!(a, Timestamp::from_epoch_secs(10));
	}

	#[test]
	fn secs_until_is_signed_and_saturating() {
		let a = Timestamp::from_epoch_secs(10);
		let b = Timestamp::from_epoch_secs(25);
		assert_eq!(a.secs_until(b), 15);
		assert_eq!(b.secs_until(a), -15);
		assert_eq!(
			Timestamp::from_epoch_secs(i64::MIN).secs_until(Timestamp::from_epoch_secs(i64::MAX)),
			i64::MAX
		);
	}
}
