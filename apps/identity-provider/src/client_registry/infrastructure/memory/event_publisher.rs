//! Publicador de eventos que los guarda en memoria, para pruebas.

use std::sync::{Arc, Mutex, PoisonError};

use crate::client_registry::application::ports::{DomainEvent, EventPublisher};

/// Registra los eventos publicados en orden. Clonarlo comparte la lista.
#[derive(Debug, Clone, Default)]
pub struct InMemoryEventPublisher {
	events: Arc<Mutex<Vec<DomainEvent>>>,
}

impl InMemoryEventPublisher {
	pub fn new() -> Self {
		Self::default()
	}

	/// Copia de los eventos publicados hasta ahora.
	pub fn published(&self) -> Vec<DomainEvent> {
		self.events
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}
}

impl EventPublisher for InMemoryEventPublisher {
	fn publish(&self, events: &[DomainEvent]) {
		self.events
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.extend_from_slice(events);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{client_id, ts};
	use crate::client_registry::domain::{Actor, ClientEvent};

	fn event(secs: i64) -> DomainEvent {
		DomainEvent::from(ClientEvent::Suspended {
			client_id: client_id(),
			occurred_at: ts(secs),
			actor: Actor::Administrator,
		})
	}

	#[test]
	fn it_records_published_events_in_order_and_clones_share_them() {
		let publisher = InMemoryEventPublisher::new();
		let view = publisher.clone();
		let port: &dyn EventPublisher = &publisher;
		assert!(view.published().is_empty());
		port.publish(&[event(1), event(2)]);
		port.publish(&[event(3)]);
		assert_eq!(view.published(), vec![event(1), event(2), event(3)]);
	}
}
