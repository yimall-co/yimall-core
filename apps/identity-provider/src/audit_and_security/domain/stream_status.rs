//! Estado de un stream SSF (FR-043, FR-044, BR-027).

use super::InvalidValue;

/// Estado que el cliente lee y cambia. `Paused` y `Disabled` descartan los
/// SETs que se generarían (FR-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamStatus {
	Enabled,
	Paused,
	Disabled,
}

impl StreamStatus {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Enabled => "enabled",
			Self::Paused => "paused",
			Self::Disabled => "disabled",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			"enabled" => Ok(Self::Enabled),
			"paused" => Ok(Self::Paused),
			"disabled" => Ok(Self::Disabled),
			_ => Err(InvalidValue::new("status")),
		}
	}

	/// ¿Se entregan SETs en este estado? Solo en `enabled` (FR-070).
	pub fn delivers(&self) -> bool {
		matches!(self, Self::Enabled)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn round_trips_and_rejects_anything_else() {
		for status in [
			StreamStatus::Enabled,
			StreamStatus::Paused,
			StreamStatus::Disabled,
		] {
			assert_eq!(StreamStatus::parse(status.as_str()), Ok(status));
		}
		for bad in ["", "Enabled", "ENABLED", "active", " paused"] {
			assert!(StreamStatus::parse(bad).is_err(), "{bad:?}");
		}
	}

	// FR-070: solo `enabled` entrega
	#[test]
	fn only_enabled_delivers() {
		assert!(StreamStatus::Enabled.delivers());
		assert!(!StreamStatus::Paused.delivers());
		assert!(!StreamStatus::Disabled.delivers());
	}
}
