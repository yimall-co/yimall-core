//! Transacción con *overlay* sobre el almacén en memoria.

use std::sync::atomic::Ordering;

use async_trait::async_trait;
use tokio::sync::MutexGuard;

use super::store::{Shared, lock_state};
use crate::audit_and_security::application::ports::{
	DetectionWindowReader, EventSelector, ProcessedEvents, Transaction, WindowCount,
};
use crate::audit_and_security::domain::{
	Alert, AlertRepository, AlertSubject, CentralEvent, CentralEventRepository, ClientIp,
	DetectionType, DetectionWindow, IpBlock, IpBlockRepository, Subject, WebhookDelivery,
	WebhookDeliveryRepository,
};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

struct EventOverlay<'a> {
	shared: &'a Shared,
	pending: Vec<CentralEvent>,
	purge_cutoff: Option<Timestamp>,
}

#[async_trait]
impl CentralEventRepository for EventOverlay<'_> {
	async fn insert_if_absent(&mut self, event: &CentralEvent) -> Result<bool, DomainError> {
		let id = event.source_event_id();
		let committed = lock_state(&self.shared.state)?
			.events
			.iter()
			.any(|known| known.source_event_id() == id);
		if committed
			|| self
				.pending
				.iter()
				.any(|known| known.source_event_id() == id)
		{
			return Ok(false);
		}
		self.pending.push(event.clone());
		Ok(true)
	}

	async fn purge_stored_at_or_before(&mut self, cutoff: Timestamp) -> Result<u64, DomainError> {
		let committed = lock_state(&self.shared.state)?
			.events
			.iter()
			.filter(|event| !event.stored_at().is_after(cutoff))
			.count();
		let before = self.pending.len();
		self.pending
			.retain(|event| event.stored_at().is_after(cutoff));
		self.purge_cutoff = Some(match self.purge_cutoff {
			Some(known) if known.is_after(cutoff) => known,
			_ => cutoff,
		});
		Ok((committed + before - self.pending.len()) as u64)
	}
}

impl EventOverlay<'_> {
	/// Eventos confirmados y pendientes de esta transacción que cuentan como
	/// fallo del `selector` (con `sub` e IP conocidos) dentro de `window`.
	fn failures(
		&self,
		selector: &EventSelector,
		window: &DetectionWindow,
	) -> Result<Vec<CentralEvent>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.events
			.iter()
			.chain(self.pending.iter())
			.filter(|event| {
				event.origin() == selector.origin
					&& selector.types.contains(event.event_type())
					&& event.subject().is_some()
					&& event.ip().is_some()
					&& window.contains(event.occurred_at())
			})
			.cloned()
			.collect())
	}
}

#[async_trait]
impl DetectionWindowReader for EventOverlay<'_> {
	async fn failures_from_ip(
		&mut self,
		selector: &EventSelector,
		ip: &ClientIp,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError> {
		let events = self.failures(selector, window)?;
		let from_ip: Vec<&CentralEvent> = events
			.iter()
			.filter(|event| event.ip() == Some(ip))
			.collect();
		let mut accounts: Vec<&Subject> = from_ip.iter().filter_map(|e| e.subject()).collect();
		accounts.sort_by(|a, b| a.as_str().cmp(b.as_str()));
		accounts.dedup();
		Ok(WindowCount {
			failures: from_ip.len() as u64,
			distinct: accounts.len() as u64,
		})
	}

	async fn failures_against_account(
		&mut self,
		selector: &EventSelector,
		sub: &Subject,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError> {
		let events = self.failures(selector, window)?;
		let against: Vec<&CentralEvent> = events
			.iter()
			.filter(|event| event.subject() == Some(sub))
			.collect();
		let mut ips: Vec<String> = against
			.iter()
			.filter_map(|e| e.ip().map(ToString::to_string))
			.collect();
		ips.sort();
		ips.dedup();
		Ok(WindowCount {
			failures: against.len() as u64,
			distinct: ips.len() as u64,
		})
	}
}

struct AlertOverlay<'a> {
	shared: &'a Shared,
	pending: Vec<Alert>,
}

#[async_trait]
impl AlertRepository for AlertOverlay<'_> {
	/// La puerta de transacciones del almacén ya serializa a todos los
	/// evaluadores: no hace falta un candado por sujeto.
	async fn lock_latest_raised_at(
		&mut self,
		detection: DetectionType,
		subject: &AlertSubject,
	) -> Result<Option<Timestamp>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.alerts
			.iter()
			.chain(self.pending.iter())
			.filter(|alert| alert.detection() == detection && alert.subject() == subject)
			.map(Alert::raised_at)
			.max())
	}

	async fn insert(&mut self, alert: &Alert) -> Result<(), DomainError> {
		self.pending.push(alert.clone());
		Ok(())
	}
}

struct IpBlockOverlay<'a> {
	shared: &'a Shared,
	/// Bloqueos nuevos o modificados en esta transacción, por id.
	changes: Vec<IpBlock>,
}

impl IpBlockOverlay<'_> {
	/// Los bloqueos tal como los ve esta transacción: lo confirmado con los
	/// cambios propios encima.
	fn effective(&self) -> Result<Vec<IpBlock>, DomainError> {
		let mut blocks = lock_state(&self.shared.state)?.ip_blocks.clone();
		for change in &self.changes {
			match blocks.iter_mut().find(|known| known.id() == change.id()) {
				Some(known) => *known = change.clone(),
				None => blocks.push(change.clone()),
			}
		}
		Ok(blocks)
	}
}

#[async_trait]
impl IpBlockRepository for IpBlockOverlay<'_> {
	/// La puerta de transacciones del almacén ya serializa todo: no hace
	/// falta un candado por IP.
	async fn lock_open(&mut self, ip: &ClientIp) -> Result<Option<IpBlock>, DomainError> {
		Ok(self
			.effective()?
			.into_iter()
			.find(|block| block.ip() == ip && block.ended().is_none()))
	}

	async fn save(&mut self, block: &IpBlock) -> Result<(), DomainError> {
		match self
			.changes
			.iter_mut()
			.find(|known| known.id() == block.id())
		{
			Some(known) => *known = block.clone(),
			None => self.changes.push(block.clone()),
		}
		Ok(())
	}
}

struct DeliveryOverlay {
	pending: Vec<WebhookDelivery>,
}

#[async_trait]
impl WebhookDeliveryRepository for DeliveryOverlay {
	async fn insert(&mut self, delivery: &WebhookDelivery) -> Result<(), DomainError> {
		self.pending.push(delivery.clone());
		Ok(())
	}
}

struct ProcessedOverlay<'a> {
	shared: &'a Shared,
	pending: Vec<(String, String)>,
}

#[async_trait]
impl ProcessedEvents for ProcessedOverlay<'_> {
	async fn mark(
		&mut self,
		subscriber: &str,
		event_id: &EventId,
		_at: Timestamp,
	) -> Result<bool, DomainError> {
		let key = (subscriber.to_owned(), event_id.as_str().to_owned());
		if lock_state(&self.shared.state)?.processed.contains(&key) || self.pending.contains(&key) {
			return Ok(false);
		}
		self.pending.push(key);
		Ok(true)
	}
}

pub(super) struct MemoryTransaction<'a> {
	shared: &'a Shared,
	events: EventOverlay<'a>,
	processed: ProcessedOverlay<'a>,
	alerts: AlertOverlay<'a>,
	ip_blocks: IpBlockOverlay<'a>,
	deliveries: DeliveryOverlay,
	/// Mantiene tomado el cerrojo de transacciones hasta soltarla.
	_gate: MutexGuard<'a, ()>,
}

impl<'a> MemoryTransaction<'a> {
	pub(super) fn new(shared: &'a Shared, gate: MutexGuard<'a, ()>) -> Self {
		Self {
			shared,
			events: EventOverlay {
				shared,
				pending: Vec::new(),
				purge_cutoff: None,
			},
			processed: ProcessedOverlay {
				shared,
				pending: Vec::new(),
			},
			alerts: AlertOverlay {
				shared,
				pending: Vec::new(),
			},
			ip_blocks: IpBlockOverlay {
				shared,
				changes: Vec::new(),
			},
			deliveries: DeliveryOverlay {
				pending: Vec::new(),
			},
			_gate: gate,
		}
	}
}

#[async_trait]
impl Transaction for MemoryTransaction<'_> {
	fn central_events(&mut self) -> &mut dyn CentralEventRepository {
		&mut self.events
	}

	fn processed_events(&mut self) -> &mut dyn ProcessedEvents {
		&mut self.processed
	}

	fn alerts(&mut self) -> &mut dyn AlertRepository {
		&mut self.alerts
	}

	fn ip_blocks(&mut self) -> &mut dyn IpBlockRepository {
		&mut self.ip_blocks
	}

	fn webhook_deliveries(&mut self) -> &mut dyn WebhookDeliveryRepository {
		&mut self.deliveries
	}

	fn detection_window(&mut self) -> &mut dyn DetectionWindowReader {
		&mut self.events
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			shared,
			events,
			processed,
			alerts,
			ip_blocks,
			deliveries,
			_gate,
		} = *self;
		if shared.fail_next_commit.swap(false, Ordering::SeqCst) {
			return Err(DomainError::unavailable(
				"fallo de almacenamiento simulado: no se guardó nada",
			));
		}
		let mut state = lock_state(&shared.state)?;
		if let Some(cutoff) = events.purge_cutoff {
			state
				.events
				.retain(|event| event.stored_at().is_after(cutoff));
		}
		state.events.extend(events.pending);
		state.processed.extend(processed.pending);
		state.alerts.extend(alerts.pending);
		for change in ip_blocks.changes {
			match state
				.ip_blocks
				.iter_mut()
				.find(|known| known.id() == change.id())
			{
				Some(known) => *known = change,
				None => state.ip_blocks.push(change),
			}
		}
		state.deliveries.extend(deliveries.pending);
		Ok(())
	}
}
