//! Mensaje del *outbox*: identificador único del evento de origen, versión de
//! contrato, tipo, agregado y carga.

use serde_json::Value;

use crate::shared_kernel::{DomainError, Timestamp};

/// Identificador único del evento de origen (UUID v4 en texto). Los
/// suscriptores lo usan para descartar duplicados (idempotencia, ADR-004).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventId(String);

impl EventId {
	/// Genera un identificador nuevo con el CSPRNG del sistema.
	pub fn generate() -> Result<Self, DomainError> {
		let mut bytes = [0_u8; 16];
		getrandom::fill(&mut bytes)
			.map_err(|_| DomainError::unavailable("la fuente de entropía del sistema falló"))?;
		// UUID v4 (RFC 9562): versión y variante.
		bytes[6] = (bytes[6] & 0x0F) | 0x40;
		bytes[8] = (bytes[8] & 0x3F) | 0x80;
		let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
		Ok(Self(format!(
			"{}-{}-{}-{}-{}",
			&hex[0..8],
			&hex[8..12],
			&hex[12..16],
			&hex[16..20],
			&hex[20..32]
		)))
	}

	/// Reconstruye un identificador guardado.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let well_formed = raw.len() == 36
			&& raw.char_indices().all(|(index, c)| match index {
				8 | 13 | 18 | 23 => c == '-',
				_ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
			});
		if well_formed {
			Ok(Self(raw.to_owned()))
		} else {
			Err(DomainError::unavailable(
				"identificador de evento del outbox malformado",
			))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Evento a insertar. Aún sin identificador ni orden: los asigna el
/// [`OutboxWriter`](super::OutboxWriter) al insertarlo.
///
/// `schema_version` es la versión del contrato del evento: dentro de una
/// versión solo se permiten cambios aditivos; uno incompatible crea una
/// versión nueva que los suscriptores deben soportar (ADR-004).
#[derive(Debug, Clone, PartialEq)]
pub struct NewOutboxMessage {
	pub schema_version: u16,
	pub event_type: String,
	pub aggregate_type: String,
	pub aggregate_id: String,
	pub payload: Value,
	pub occurred_at: Timestamp,
}

/// Evento ya guardado en el *outbox*. `seq` es el orden de inserción: dentro
/// de un agregado, el orden de entrega.
#[derive(Debug, Clone, PartialEq)]
pub struct OutboxMessage {
	pub seq: i64,
	pub event_id: EventId,
	pub schema_version: u16,
	pub event_type: String,
	pub aggregate_type: String,
	pub aggregate_id: String,
	pub payload: Value,
	pub occurred_at: Timestamp,
}

impl OutboxMessage {
	pub fn from_new(seq: i64, event_id: EventId, new: NewOutboxMessage) -> Self {
		Self {
			seq,
			event_id,
			schema_version: new.schema_version,
			event_type: new.event_type,
			aggregate_type: new.aggregate_type,
			aggregate_id: new.aggregate_id,
			payload: new.payload,
			occurred_at: new.occurred_at,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn generated_ids_are_unique_well_formed_uuid_v4() {
		let a = EventId::generate().unwrap();
		let b = EventId::generate().unwrap();
		assert_ne!(a, b);
		assert_eq!(EventId::parse(a.as_str()).unwrap(), a);
		assert_eq!(a.as_str().len(), 36);
		assert_eq!(&a.as_str()[14..15], "4");
		assert!(matches!(&a.as_str()[19..20], "8" | "9" | "a" | "b"));
	}

	#[test]
	fn malformed_ids_are_rejected() {
		for bad in [
			"",
			"nope",
			"00000000-0000-0000-0000-00000000000",
			"0000000g-0000-0000-0000-000000000000",
			"00000000_0000-0000-0000-000000000000",
			"0000000A-0000-0000-0000-000000000000",
		] {
			assert!(EventId::parse(bad).is_err(), "{bad}");
		}
	}
}
