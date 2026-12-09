//! Retención de 90 días de la copia central (FR-005, BR-028, NFR-006).

use std::sync::Arc;

use super::ports::{Clock, UnitOfWork};
use crate::audit_and_security::domain::RETENTION_SECS;
use crate::shared_kernel::DomainError;

/// Elimina los eventos cuyo `stored_at` cumplió 90 días. Lo ejecutará un
/// proceso periódico (cableado en T-07); aquí solo el caso de uso.
pub struct PurgeExpiredEvents {
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl PurgeExpiredEvents {
	pub fn new(uow: Arc<dyn UnitOfWork>, clock: Arc<dyn Clock>) -> Self {
		Self { uow, clock }
	}

	/// Devuelve cuántos eventos eliminó. Un evento guardado hace 90 días o
	/// más sale; uno de 89 sigue.
	pub async fn run(&self) -> Result<u64, DomainError> {
		let cutoff = self.clock.now().plus_secs(-RETENTION_SECS);
		let mut tx = self.uow.begin().await?;
		let purged = tx
			.central_events()
			.purge_stored_at_or_before(cutoff)
			.await?;
		tx.commit().await?;
		Ok(purged)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::application::ports::{CentralEventQueries, EventFilter};
	use crate::audit_and_security::domain::{
		CentralEvent, EventType, NewCentralEvent, OriginContext,
	};
	use crate::audit_and_security::infrastructure::memory::{InMemoryStore, ManualClock};
	use crate::outbox::EventId;
	use crate::shared_kernel::Timestamp;

	const NOW: i64 = 1_800_000_000;
	const DAY: i64 = 86_400;

	fn stored_days_ago(n: u64, days: i64) -> CentralEvent {
		CentralEvent::register(
			NewCentralEvent {
				source_event_id: EventId::parse(&format!("00000000-0000-4000-8000-{n:012x}"))
					.unwrap(),
				origin: OriginContext::KeyManagement,
				event_type: EventType::parse("key_revoked").unwrap(),
				subject: None,
				client_id: None,
				ip: None,
				occurred_at: Timestamp::from_epoch_secs(NOW - 400 * DAY),
				payload: serde_json::json!({}),
			},
			Timestamp::from_epoch_secs(NOW - days * DAY),
		)
	}

	// FR-005 / BR-028: 89 días siguen; 90 ya no
	#[tokio::test]
	async fn events_stored_90_days_ago_are_purged_and_89_stay() {
		let store = InMemoryStore::new();
		let mut tx = store.begin().await.unwrap();
		for (n, days) in [(1, 90), (2, 89), (3, 200), (4, 0)] {
			assert!(
				tx.central_events()
					.insert_if_absent(&stored_days_ago(n, days))
					.await
					.unwrap()
			);
		}
		tx.commit().await.unwrap();

		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(NOW)));
		let purge = PurgeExpiredEvents::new(Arc::new(store.clone()), clock);
		assert_eq!(purge.run().await, Ok(2));
		let left = store.search(&EventFilter::default(), 1).await.unwrap();
		assert_eq!(left.events.len(), 2);
		assert_eq!(purge.run().await, Ok(0));
	}
}
