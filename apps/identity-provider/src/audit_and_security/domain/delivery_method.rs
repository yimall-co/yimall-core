//! Método de entrega de un stream (BR-012, FR-038).

use super::InvalidValue;

/// URN del método push (RFC 8935).
pub const PUSH_URN: &str = "urn:ietf:rfc:8935";
/// URN del método poll (RFC 8936).
pub const POLL_URN: &str = "urn:ietf:rfc:8936";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeliveryMethod {
	Push,
	Poll,
}

impl DeliveryMethod {
	pub fn urn(&self) -> &'static str {
		match self {
			Self::Push => PUSH_URN,
			Self::Poll => POLL_URN,
		}
	}

	/// Valor almacenado.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Push => "push",
			Self::Poll => "poll",
		}
	}

	/// Acepta el URN de SSF o el nombre corto (`push`, `poll`).
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			PUSH_URN | "push" => Ok(Self::Push),
			POLL_URN | "poll" => Ok(Self::Poll),
			_ => Err(InvalidValue::new("method")),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn accepts_urn_and_short_name_only() {
		assert_eq!(DeliveryMethod::parse(PUSH_URN), Ok(DeliveryMethod::Push));
		assert_eq!(DeliveryMethod::parse("push"), Ok(DeliveryMethod::Push));
		assert_eq!(DeliveryMethod::parse(POLL_URN), Ok(DeliveryMethod::Poll));
		assert_eq!(DeliveryMethod::parse("poll"), Ok(DeliveryMethod::Poll));
		for bad in ["", "PUSH", "urn:ietf:rfc:1", "webhook"] {
			assert!(DeliveryMethod::parse(bad).is_err(), "{bad:?}");
		}
	}

	#[test]
	fn urn_and_stored_name_are_stable() {
		assert_eq!(DeliveryMethod::Push.urn(), "urn:ietf:rfc:8935");
		assert_eq!(DeliveryMethod::Poll.urn(), "urn:ietf:rfc:8936");
		assert_eq!(DeliveryMethod::Push.as_str(), "push");
		assert_eq!(DeliveryMethod::Poll.as_str(), "poll");
	}
}
