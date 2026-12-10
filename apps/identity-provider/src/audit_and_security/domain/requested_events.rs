//! Eventos que el cliente pide recibir (FR-038, FR-041, FR-046).

use super::{InvalidValue, SignalType};

const MAX_ENTRIES: usize = 50;
const MAX_ENTRY_LEN: usize = 200;

/// Lista ordenada y sin repetidos de tipos de evento pedidos. Un nombre
/// corto conocido se normaliza a su URI; cualquier otro valor se conserva
/// tal cual (el cliente puede pedir lo que este transmisor no soporta: solo
/// se entrega la intersección, FR-046).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedEvents(Vec<String>);

impl RequestedEvents {
	pub fn parse<'a>(raw: impl IntoIterator<Item = &'a str>) -> Result<Self, InvalidValue> {
		let invalid = || InvalidValue::new("events_requested");
		let mut entries = Vec::new();
		for item in raw {
			let valid = !item.is_empty()
				&& item.len() <= MAX_ENTRY_LEN
				&& !item.chars().any(|c| c.is_whitespace() || c.is_control());
			if !valid {
				return Err(invalid());
			}
			entries.push(
				SignalType::recognize(item)
					.map_or_else(|| item.to_owned(), |signal| signal.uri().to_owned()),
			);
		}
		entries.sort();
		entries.dedup();
		if entries.is_empty() || entries.len() > MAX_ENTRIES {
			return Err(invalid());
		}
		Ok(Self(entries))
	}

	/// Rehidratación desde persistencia (ya normalizada).
	pub fn restore(entries: Vec<String>) -> Result<Self, InvalidValue> {
		Self::parse(entries.iter().map(String::as_str))
	}

	pub fn as_slice(&self) -> &[String] {
		&self.0
	}

	/// Pedidos ∩ soportados (BR-016), en el orden de `SignalType::ALL`.
	pub fn delivered(&self) -> Vec<SignalType> {
		SignalType::ALL
			.into_iter()
			.filter(|signal| self.0.iter().any(|entry| entry == signal.uri()))
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn short_names_normalize_to_uris_and_duplicates_collapse() {
		let events =
			RequestedEvents::parse(["session-revoked", SignalType::SessionRevoked.uri()]).unwrap();
		assert_eq!(events.as_slice(), [SignalType::SessionRevoked.uri()]);
	}

	// FR-046: se entrega pedidos ∩ BR-016
	#[test]
	fn delivered_is_the_intersection_with_the_supported_signals() {
		let events = RequestedEvents::parse([
			"account-disabled",
			"https://example.com/event/unknown",
			"session-revoked",
		])
		.unwrap();
		assert_eq!(events.as_slice().len(), 3);
		assert_eq!(
			events.delivered(),
			vec![SignalType::SessionRevoked, SignalType::AccountDisabled]
		);
		let only_unknown = RequestedEvents::parse(["https://example.com/event/unknown"]).unwrap();
		assert!(only_unknown.delivered().is_empty());
	}

	#[test]
	fn rejects_empty_lists_blank_entries_and_oversized_input() {
		assert!(RequestedEvents::parse([]).is_err());
		let long = "x".repeat(201);
		for bad in ["", "con espacio", "a\u{0}b", long.as_str()] {
			assert!(RequestedEvents::parse([bad]).is_err(), "{bad:?}");
		}
		let many: Vec<String> = (0..51).map(|n| format!("e{n}")).collect();
		assert!(RequestedEvents::parse(many.iter().map(String::as_str)).is_err());
	}
}
