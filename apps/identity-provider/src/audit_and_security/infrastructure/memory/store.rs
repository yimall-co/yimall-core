//! Almacén compartido en memoria.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;

use super::transaction::MemoryTransaction;
use crate::audit_and_security::application::ports::{
	AlertFilter, AlertPage, AlertQueries, BlockStateFilter, CentralEventQueries, EventFilter,
	EventPage, IpBlockFilter, IpBlockPage, IpBlockQueries, PAGE_SIZE, Transaction, UnitOfWork,
	WebhookDeliveryStore,
};
use crate::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, CentralEvent, ClientIp, IpBlock, WEBHOOK_LEASE_SECS,
	WebhookDelivery,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Estado confirmado. `events` conserva el orden de inserción.
#[derive(Default)]
pub(super) struct State {
	pub(super) events: Vec<CentralEvent>,
	/// Alertas confirmadas, en orden de creación.
	pub(super) alerts: Vec<Alert>,
	/// Pares (suscriptor, identificador del evento) ya procesados.
	pub(super) processed: HashSet<(String, String)>,
	/// Bloqueos de IP en orden de creación (el historial se conserva).
	pub(super) ip_blocks: Vec<IpBlock>,
	/// Entregas al webhook en orden de creación.
	pub(super) deliveries: Vec<WebhookDelivery>,
}

#[derive(Default)]
pub(super) struct Shared {
	/// Serializa las transacciones: se toma en `begin` y se suelta al
	/// confirmar o descartar.
	pub(super) gate: tokio::sync::Mutex<()>,
	pub(super) state: Mutex<State>,
	pub(super) fail_next_commit: AtomicBool,
}

/// Bloquea el estado; un cerrojo envenenado se reporta como fallo de
/// almacenamiento.
pub(super) fn lock_state(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, DomainError> {
	state
		.lock()
		.map_err(|_| DomainError::unavailable("el almacén en memoria quedó inutilizable"))
}

/// Almacén en memoria: implementa `UnitOfWork`, `CentralEventQueries`,
/// `AlertQueries`, `IpBlockQueries` y `WebhookDeliveryStore`.
/// Clonarlo comparte el estado.
#[derive(Clone, Default)]
pub struct InMemoryStore {
	shared: Arc<Shared>,
}

impl InMemoryStore {
	pub fn new() -> Self {
		Self::default()
	}

	/// Solo para pruebas: hace que el próximo `commit` falle con
	/// `DomainError::Unavailable` sin guardar nada. Es de un solo uso.
	pub fn fail_next_commit(&self) {
		self.shared.fail_next_commit.store(true, Ordering::SeqCst);
	}

	/// Solo para pruebas: cuántos eventos hay en la copia.
	pub fn len(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.events.len())
	}

	pub fn is_empty(&self) -> bool {
		self.len() == 0
	}

	/// Solo para pruebas: cuántas entregas al webhook hay confirmadas.
	pub fn delivery_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.deliveries.len())
	}

	/// Solo para pruebas: cuántos bloqueos (vigentes o no) hay confirmados.
	pub fn ip_block_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.ip_blocks.len())
	}

	/// Solo para pruebas: cuántas alertas hay confirmadas.
	pub fn alert_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.alerts.len())
	}
}

#[async_trait]
impl UnitOfWork for InMemoryStore {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let gate = self.shared.gate.lock().await;
		Ok(Box::new(MemoryTransaction::new(&self.shared, gate)))
	}
}

fn matches(event: &CentralEvent, filter: &EventFilter) -> bool {
	filter.origin.is_none_or(|origin| event.origin() == origin)
		&& filter
			.subject
			.as_ref()
			.is_none_or(|sub| event.subject() == Some(sub))
		&& filter
			.client_id
			.as_ref()
			.is_none_or(|client| event.client_id() == Some(client))
		&& filter
			.event_type
			.as_ref()
			.is_none_or(|kind| event.event_type() == kind)
		&& filter
			.from
			.is_none_or(|from| !event.occurred_at().is_before(from))
		&& filter.to.is_none_or(|to| !event.occurred_at().is_after(to))
}

#[async_trait]
impl CentralEventQueries for InMemoryStore {
	async fn search(&self, filter: &EventFilter, page: u32) -> Result<EventPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &CentralEvent)> = state
			.events
			.iter()
			.enumerate()
			.filter(|(_, event)| matches(event, filter))
			.collect();
		// Del más reciente al más antiguo; a igual instante, el último en
		// guardarse primero (como `id DESC` en PostgreSQL).
		found.sort_by(|(ia, a), (ib, b)| {
			b.occurred_at()
				.cmp(&a.occurred_at())
				.then_with(|| ib.cmp(ia))
		});
		let skip = (page.max(1) as usize - 1).saturating_mul(PAGE_SIZE);
		let mut events: Vec<CentralEvent> = found
			.into_iter()
			.skip(skip)
			.take(PAGE_SIZE + 1)
			.map(|(_, event)| event.clone())
			.collect();
		let has_more = events.len() > PAGE_SIZE;
		events.truncate(PAGE_SIZE);
		Ok(EventPage { events, has_more })
	}
}

fn alert_matches(alert: &Alert, filter: &AlertFilter) -> bool {
	filter
		.detection
		.is_none_or(|kind| alert.detection() == kind)
		&& filter
			.ip
			.is_none_or(|ip| alert.subject() == &AlertSubject::Ip(ip))
		&& filter
			.subject
			.as_ref()
			.is_none_or(|sub| alert.subject() == &AlertSubject::Account(sub.clone()))
		&& filter
			.client_id
			.as_ref()
			.is_none_or(|client| alert.subject() == &AlertSubject::Client(client.clone()))
		&& filter
			.from
			.is_none_or(|from| !alert.raised_at().is_before(from))
		&& filter.to.is_none_or(|to| !alert.raised_at().is_after(to))
}

#[async_trait]
impl AlertQueries for InMemoryStore {
	async fn search(&self, filter: &AlertFilter, page: u32) -> Result<AlertPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &Alert)> = state
			.alerts
			.iter()
			.enumerate()
			.filter(|(_, alert)| alert_matches(alert, filter))
			.collect();
		// De la más reciente a la más antigua; a igual instante, la última
		// en crearse primero (como `id DESC` en PostgreSQL).
		found
			.sort_by(|(ia, a), (ib, b)| b.raised_at().cmp(&a.raised_at()).then_with(|| ib.cmp(ia)));
		let skip = (page.max(1) as usize - 1).saturating_mul(PAGE_SIZE);
		let mut alerts: Vec<Alert> = found
			.into_iter()
			.skip(skip)
			.take(PAGE_SIZE + 1)
			.map(|(_, alert)| alert.clone())
			.collect();
		let has_more = alerts.len() > PAGE_SIZE;
		alerts.truncate(PAGE_SIZE);
		Ok(AlertPage { alerts, has_more })
	}
}

#[async_trait]
impl IpBlockQueries for InMemoryStore {
	async fn search(
		&self,
		filter: &IpBlockFilter,
		page: u32,
		now: Timestamp,
	) -> Result<IpBlockPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &IpBlock)> = state
			.ip_blocks
			.iter()
			.enumerate()
			.filter(|(_, block)| {
				filter.ip.is_none_or(|ip| *block.ip() == ip)
					&& filter.state.is_none_or(|wanted| {
						let active = block.is_active(now);
						(wanted == BlockStateFilter::Active) == active
					})
			})
			.collect();
		// Del más reciente al más antiguo por inicio; a igual inicio, el
		// último en crearse primero (como `id DESC` en PostgreSQL).
		found.sort_by(|(ia, a), (ib, b)| {
			b.started_at().cmp(&a.started_at()).then_with(|| ib.cmp(ia))
		});
		let skip = (page.max(1) as usize - 1).saturating_mul(PAGE_SIZE);
		let mut blocks: Vec<IpBlock> = found
			.into_iter()
			.skip(skip)
			.take(PAGE_SIZE + 1)
			.map(|(_, block)| block.clone())
			.collect();
		let has_more = blocks.len() > PAGE_SIZE;
		blocks.truncate(PAGE_SIZE);
		Ok(IpBlockPage { blocks, has_more })
	}

	async fn active_for(
		&self,
		ip: &ClientIp,
		now: Timestamp,
	) -> Result<Option<IpBlock>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.ip_blocks
			.iter()
			.filter(|block| block.ip() == ip && block.is_active(now))
			.max_by_key(|block| block.started_at())
			.cloned())
	}
}

#[async_trait]
impl WebhookDeliveryStore for InMemoryStore {
	async fn claim_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<WebhookDelivery>, DomainError> {
		let mut state = lock_state(&self.shared.state)?;
		let mut due: Vec<usize> = state
			.deliveries
			.iter()
			.enumerate()
			.filter(|(_, delivery)| delivery.is_due(now))
			.map(|(index, _)| index)
			.collect();
		due.sort_by_key(|index| (state.deliveries[*index].next_attempt_at(), *index));
		due.truncate(limit as usize);
		let mut claimed = Vec::new();
		for index in due {
			let leased = leased(&state.deliveries[index], now)?;
			state.deliveries[index] = leased.clone();
			claimed.push(leased);
		}
		Ok(claimed)
	}

	async fn save_outcome(&self, delivery: &WebhookDelivery) -> Result<(), DomainError> {
		let mut state = lock_state(&self.shared.state)?;
		let slot = state
			.deliveries
			.iter_mut()
			.find(|known| known.alert_id() == delivery.alert_id())
			.ok_or_else(|| DomainError::unavailable("entrega desconocida"))?;
		*slot = delivery.clone();
		Ok(())
	}

	async fn find(&self, alert_id: &AlertId) -> Result<Option<WebhookDelivery>, DomainError> {
		Ok(lock_state(&self.shared.state)?
			.deliveries
			.iter()
			.find(|delivery| delivery.alert_id() == alert_id)
			.cloned())
	}
}

/// La misma entrega con su siguiente intento empujado al fin del
/// arrendamiento.
fn leased(delivery: &WebhookDelivery, now: Timestamp) -> Result<WebhookDelivery, DomainError> {
	use crate::audit_and_security::domain::WebhookDeliverySnapshot;
	WebhookDelivery::restore(WebhookDeliverySnapshot {
		alert_id: delivery.alert_id().clone(),
		body: delivery.body().to_owned(),
		created_at: delivery.created_at(),
		failed_attempts: delivery.failed_attempts(),
		next_attempt_at: now.plus_secs(WEBHOOK_LEASE_SECS),
		delivered_at: delivery.delivered_at(),
	})
	.map_err(|_| DomainError::unavailable("entrega incoherente"))
}
