//! Almacén compartido en memoria.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;

use super::transaction::MemoryTransaction;
use crate::audit_and_security::application::ports::{
	AlertFilter, AlertPage, AlertQueries, AuditEventFilter, AuditEventLog, AuditEventPage,
	AuditEventQueries, BlockStateFilter, CentralEventQueries, EventFilter, EventPage,
	IpBlockFilter, IpBlockPage, IpBlockQueries, PAGE_SIZE, PendingSetStore, StreamQueries,
	Transaction, UnitOfWork, WebhookDeliveryStore,
};
use crate::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, AuditEvent, CentralEvent, ClientId, ClientIp, DeliveryMethod,
	IpBlock, Jti, PendingSet, SetState, Stream, StreamStatus, Subject, WEBHOOK_LEASE_SECS,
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
	/// Streams SSF, a lo sumo uno por `client_id`.
	pub(super) streams: Vec<Stream>,
	/// SETs generados, en orden de creación.
	pub(super) pending_sets: Vec<PendingSet>,
	/// `client_id` guardados por cuenta (FR-080), en orden de alta.
	pub(super) account_clients: Vec<(Subject, ClientId)>,
	/// Auditoría propia, en orden de registro. Solo crece (BR-019).
	pub(super) audit_events: Vec<AuditEvent>,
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
/// `AlertQueries`, `IpBlockQueries`, `StreamQueries`, `PendingSetStore` y
/// `WebhookDeliveryStore`.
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

	/// Solo para pruebas: cuántos streams hay confirmados.
	pub fn stream_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.streams.len())
	}

	/// Solo para pruebas: cuántos SETs (en cualquier estado) hay confirmados.
	pub fn pending_set_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.pending_sets.len())
	}

	/// Solo para pruebas: cuántos eventos de auditoría propia hay
	/// confirmados.
	pub fn audit_event_count(&self) -> usize {
		lock_state(&self.shared.state).map_or(0, |state| state.audit_events.len())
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

	async fn open_expired(&self, now: Timestamp, limit: u32) -> Result<Vec<ClientIp>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(Timestamp, usize, ClientIp)> = state
			.ip_blocks
			.iter()
			.enumerate()
			.filter(|(_, block)| block.ended().is_none() && !now.is_before(block.expires_at()))
			.map(|(index, block)| (block.expires_at(), index, *block.ip()))
			.collect();
		found.sort_by_key(|(expires_at, index, _)| (*expires_at, *index));
		Ok(found
			.into_iter()
			.take(limit as usize)
			.map(|(_, _, ip)| ip)
			.collect())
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

fn audit_matches(event: &AuditEvent, filter: &AuditEventFilter) -> bool {
	filter.kind.is_none_or(|kind| event.kind() == kind)
		&& filter
			.client_id
			.as_ref()
			.is_none_or(|client| event.client_id() == Some(client))
		&& filter.ip.is_none_or(|ip| event.ip() == Some(&ip))
		&& filter.from.is_none_or(|from| !event.at().is_before(from))
		&& filter.to.is_none_or(|to| !event.at().is_after(to))
}

#[async_trait]
impl AuditEventQueries for InMemoryStore {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &AuditEvent)> = state
			.audit_events
			.iter()
			.enumerate()
			.filter(|(_, event)| audit_matches(event, filter))
			.collect();
		// Del más reciente al más antiguo; a igual instante, el último en
		// registrarse primero (como `id DESC` en PostgreSQL).
		found.sort_by(|(ia, a), (ib, b)| b.at().cmp(&a.at()).then_with(|| ib.cmp(ia)));
		let skip = (page.max(1) as usize - 1).saturating_mul(PAGE_SIZE);
		let mut events: Vec<AuditEvent> = found
			.into_iter()
			.skip(skip)
			.take(PAGE_SIZE + 1)
			.map(|(_, event)| event.clone())
			.collect();
		let has_more = events.len() > PAGE_SIZE;
		events.truncate(PAGE_SIZE);
		Ok(AuditEventPage { events, has_more })
	}
}

#[async_trait]
impl AuditEventLog for InMemoryStore {
	/// Registro suelto: se confirma de inmediato (sin esperar la puerta de
	/// transacciones, como una sentencia única en PostgreSQL).
	async fn append(&self, event: &AuditEvent) -> Result<(), DomainError> {
		lock_state(&self.shared.state)?
			.audit_events
			.push(event.clone());
		Ok(())
	}
}

#[async_trait]
impl StreamQueries for InMemoryStore {
	async fn find(&self, client_id: &ClientId) -> Result<Option<Stream>, DomainError> {
		Ok(lock_state(&self.shared.state)?
			.streams
			.iter()
			.find(|stream| stream.client_id() == client_id)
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

#[async_trait]
impl PendingSetStore for InMemoryStore {
	async fn claim_unsigned_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let mut state = lock_state(&self.shared.state)?;
		let mut due: Vec<usize> = state
			.pending_sets
			.iter()
			.enumerate()
			.filter(|(_, set)| set.is_due_for_signing(now))
			.map(|(index, _)| index)
			.collect();
		due.sort_by_key(|index| (state.pending_sets[*index].next_sign_attempt_at(), *index));
		due.truncate(limit as usize);
		// Se entregan del más antiguo al más reciente, como en PostgreSQL.
		due.sort_by_key(|index| (state.pending_sets[*index].generated_at(), *index));
		let mut claimed = Vec::new();
		for index in due {
			let set = &mut state.pending_sets[index];
			set.lease_signing(now);
			claimed.push(set.clone());
		}
		Ok(claimed)
	}

	async fn save(&self, set: &PendingSet) -> Result<(), DomainError> {
		let mut state = lock_state(&self.shared.state)?;
		let slot = state
			.pending_sets
			.iter_mut()
			.find(|known| known.jti() == set.jti())
			.ok_or_else(|| DomainError::unavailable("SET desconocido"))?;
		*slot = set.clone();
		Ok(())
	}

	async fn find(&self, jti: &Jti) -> Result<Option<PendingSet>, DomainError> {
		Ok(lock_state(&self.shared.state)?
			.pending_sets
			.iter()
			.find(|set| set.jti() == jti)
			.cloned())
	}

	async fn deliverable_for_client(
		&self,
		client_id: &ClientId,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &PendingSet)> = state
			.pending_sets
			.iter()
			.enumerate()
			.filter(|(_, set)| {
				set.client_id() == client_id
					&& set.state() == SetState::Pending
					&& set.jws().is_some()
			})
			.collect();
		found.sort_by_key(|(index, set)| (set.generated_at(), *index));
		Ok(found
			.into_iter()
			.take(limit as usize)
			.map(|(_, set)| set.clone())
			.collect())
	}

	async fn claim_push_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let mut state = lock_state(&self.shared.state)?;
		let mut due: Vec<usize> = state
			.pending_sets
			.iter()
			.enumerate()
			.filter(|(_, set)| {
				set.is_due_for_push(now)
					&& state.streams.iter().any(|stream| {
						stream.client_id() == set.client_id()
							&& stream.status() == StreamStatus::Enabled
							&& stream.delivery().method() == DeliveryMethod::Push
					})
			})
			.map(|(index, _)| index)
			.collect();
		due.sort_by_key(|index| (state.pending_sets[*index].generated_at(), *index));
		due.truncate(limit as usize);
		let mut claimed = Vec::new();
		for index in due {
			let set = &mut state.pending_sets[index];
			set.lease_delivery(now);
			claimed.push(set.clone());
		}
		Ok(claimed)
	}

	async fn poll_expired(
		&self,
		generated_before: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		let mut found: Vec<(usize, &PendingSet)> = state
			.pending_sets
			.iter()
			.enumerate()
			.filter(|(_, set)| {
				set.state() == SetState::Pending
					&& set.jws().is_some()
					&& !generated_before.is_before(set.generated_at())
					&& state.streams.iter().any(|stream| {
						stream.client_id() == set.client_id()
							&& stream.delivery().method() == DeliveryMethod::Poll
					})
			})
			.collect();
		found.sort_by_key(|(index, set)| (set.generated_at(), *index));
		Ok(found
			.into_iter()
			.take(limit as usize)
			.map(|(_, set)| set.clone())
			.collect())
	}
}
