//! Transacción con *overlay* sobre el almacén en memoria.

use std::sync::atomic::Ordering;

use async_trait::async_trait;
use tokio::sync::MutexGuard;

use super::store::{Shared, lock_state};
use crate::audit_and_security::application::ports::{
	CorrelatedEventReader, DetectionWindowReader, EventSelector, ProcessedEvents, Transaction,
	WindowCount,
};
use crate::audit_and_security::domain::{
	AccountClientRepository, Alert, AlertRepository, AlertSubject, AuditEvent,
	AuditEventRepository, CentralEvent, CentralEventRepository, ClientId, ClientIp, DetectionType,
	DetectionWindow, EventType, IpBlock, IpBlockRepository, OriginContext, PendingSet,
	PendingSetRepository, SetState, Stream, StreamRepository, Subject, WebhookDelivery,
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

#[async_trait]
impl CorrelatedEventReader for EventOverlay<'_> {
	async fn with_correlation(
		&mut self,
		origin: OriginContext,
		types: &[EventType],
		correlation_id: &str,
	) -> Result<Vec<CentralEvent>, DomainError> {
		let state = lock_state(&self.shared.state)?;
		Ok(state
			.events
			.iter()
			.chain(self.pending.iter())
			.filter(|event| {
				event.origin() == origin
					&& types.contains(event.event_type())
					&& event
						.payload()
						.get("correlation_id")
						.and_then(|v| v.as_str())
						== Some(correlation_id)
			})
			.cloned()
			.collect())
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

struct AuditOverlay {
	pending: Vec<AuditEvent>,
}

#[async_trait]
impl AuditEventRepository for AuditOverlay {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		self.pending.push(event.clone());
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

/// Un cambio de stream hecho en la transacción, en orden.
enum StreamChange {
	Put(Stream),
	Delete(ClientId),
}

struct StreamOverlay<'a> {
	shared: &'a Shared,
	changes: Vec<StreamChange>,
}

impl StreamOverlay<'_> {
	/// El stream del cliente tal como lo ve esta transacción: lo confirmado
	/// con los cambios propios encima.
	fn effective(&self, client_id: &ClientId) -> Result<Option<Stream>, DomainError> {
		let mut found = lock_state(&self.shared.state)?
			.streams
			.iter()
			.find(|stream| stream.client_id() == client_id)
			.cloned();
		for change in &self.changes {
			match change {
				StreamChange::Put(stream) if stream.client_id() == client_id => {
					found = Some(stream.clone());
				}
				StreamChange::Delete(deleted) if deleted == client_id => found = None,
				_ => {}
			}
		}
		Ok(found)
	}
}

#[async_trait]
impl StreamRepository for StreamOverlay<'_> {
	async fn insert_if_absent(&mut self, stream: &Stream) -> Result<bool, DomainError> {
		if self.effective(stream.client_id())?.is_some() {
			return Ok(false);
		}
		self.changes.push(StreamChange::Put(stream.clone()));
		Ok(true)
	}

	/// La puerta de transacciones del almacén ya serializa todo: no hace
	/// falta un candado por cliente.
	async fn lock_by_client(
		&mut self,
		client_id: &ClientId,
	) -> Result<Option<Stream>, DomainError> {
		self.effective(client_id)
	}

	async fn save(&mut self, stream: &Stream) -> Result<(), DomainError> {
		if self.effective(stream.client_id())?.is_none() {
			return Err(DomainError::unavailable("stream desconocido"));
		}
		self.changes.push(StreamChange::Put(stream.clone()));
		Ok(())
	}

	async fn delete(&mut self, client_id: &ClientId) -> Result<bool, DomainError> {
		if self.effective(client_id)?.is_none() {
			return Ok(false);
		}
		self.changes.push(StreamChange::Delete(client_id.clone()));
		Ok(true)
	}
}

/// Un cambio de SETs hecho en la transacción, en orden.
enum SetChange {
	Insert(PendingSet),
	DeleteClient(ClientId),
}

struct PendingSetOverlay<'a> {
	shared: &'a Shared,
	changes: Vec<SetChange>,
}

#[async_trait]
impl PendingSetRepository for PendingSetOverlay<'_> {
	async fn insert(&mut self, set: &PendingSet) -> Result<(), DomainError> {
		let committed = lock_state(&self.shared.state)?
			.pending_sets
			.iter()
			.any(|known| known.jti() == set.jti());
		let own = self
			.changes
			.iter()
			.any(|change| matches!(change, SetChange::Insert(known) if known.jti() == set.jti()));
		if committed || own {
			return Err(DomainError::unavailable("jti repetido"));
		}
		self.changes.push(SetChange::Insert(set.clone()));
		Ok(())
	}

	async fn discard_for_client(&mut self, client_id: &ClientId) -> Result<u64, DomainError> {
		// Los SETs del cliente tal como los ve esta transacción.
		let mut visible: Vec<PendingSet> = lock_state(&self.shared.state)?
			.pending_sets
			.iter()
			.filter(|set| set.client_id() == client_id)
			.cloned()
			.collect();
		for change in &self.changes {
			match change {
				SetChange::Insert(set) if set.client_id() == client_id => {
					visible.push(set.clone());
				}
				SetChange::DeleteClient(deleted) if deleted == client_id => visible.clear(),
				_ => {}
			}
		}
		let pending = visible
			.iter()
			.filter(|set| set.state() == SetState::Pending)
			.count();
		self.changes
			.push(SetChange::DeleteClient(client_id.clone()));
		Ok(pending as u64)
	}
}

/// Un cambio de los `client_id` guardados por cuenta, en orden.
enum AccountChange {
	Remember(Subject, Vec<ClientId>),
	Forget(Subject),
}

struct AccountClientOverlay<'a> {
	shared: &'a Shared,
	changes: Vec<AccountChange>,
}

#[async_trait]
impl AccountClientRepository for AccountClientOverlay<'_> {
	async fn remember(
		&mut self,
		sub: &Subject,
		clients: &[ClientId],
		_at: Timestamp,
	) -> Result<(), DomainError> {
		self.changes
			.push(AccountChange::Remember(sub.clone(), clients.to_vec()));
		Ok(())
	}

	async fn recall(&mut self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let mut found: Vec<ClientId> = lock_state(&self.shared.state)?
			.account_clients
			.iter()
			.filter(|(known, _)| known == sub)
			.map(|(_, client)| client.clone())
			.collect();
		for change in &self.changes {
			match change {
				AccountChange::Remember(known, clients) if known == sub => {
					for client in clients {
						if !found.contains(client) {
							found.push(client.clone());
						}
					}
				}
				AccountChange::Forget(known) if known == sub => found.clear(),
				_ => {}
			}
		}
		Ok(found)
	}

	async fn forget(&mut self, sub: &Subject) -> Result<(), DomainError> {
		self.changes.push(AccountChange::Forget(sub.clone()));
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
	audit: AuditOverlay,
	ip_blocks: IpBlockOverlay<'a>,
	deliveries: DeliveryOverlay,
	streams: StreamOverlay<'a>,
	pending_sets: PendingSetOverlay<'a>,
	account_clients: AccountClientOverlay<'a>,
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
			audit: AuditOverlay {
				pending: Vec::new(),
			},
			ip_blocks: IpBlockOverlay {
				shared,
				changes: Vec::new(),
			},
			deliveries: DeliveryOverlay {
				pending: Vec::new(),
			},
			streams: StreamOverlay {
				shared,
				changes: Vec::new(),
			},
			pending_sets: PendingSetOverlay {
				shared,
				changes: Vec::new(),
			},
			account_clients: AccountClientOverlay {
				shared,
				changes: Vec::new(),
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

	fn audit_events(&mut self) -> &mut dyn AuditEventRepository {
		&mut self.audit
	}

	fn ip_blocks(&mut self) -> &mut dyn IpBlockRepository {
		&mut self.ip_blocks
	}

	fn webhook_deliveries(&mut self) -> &mut dyn WebhookDeliveryRepository {
		&mut self.deliveries
	}

	fn streams(&mut self) -> &mut dyn StreamRepository {
		&mut self.streams
	}

	fn pending_sets(&mut self) -> &mut dyn PendingSetRepository {
		&mut self.pending_sets
	}

	fn account_clients(&mut self) -> &mut dyn AccountClientRepository {
		&mut self.account_clients
	}

	fn correlated_events(&mut self) -> &mut dyn CorrelatedEventReader {
		&mut self.events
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
			audit,
			ip_blocks,
			deliveries,
			streams,
			pending_sets,
			account_clients,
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
		state.audit_events.extend(audit.pending);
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
		for change in streams.changes {
			match change {
				StreamChange::Put(stream) => {
					match state
						.streams
						.iter_mut()
						.find(|known| known.client_id() == stream.client_id())
					{
						Some(known) => *known = stream,
						None => state.streams.push(stream),
					}
				}
				StreamChange::Delete(client_id) => {
					state
						.streams
						.retain(|known| known.client_id() != &client_id);
				}
			}
		}
		for change in pending_sets.changes {
			match change {
				SetChange::Insert(set) => state.pending_sets.push(set),
				SetChange::DeleteClient(client_id) => {
					state
						.pending_sets
						.retain(|known| known.client_id() != &client_id);
				}
			}
		}
		for change in account_clients.changes {
			match change {
				AccountChange::Remember(sub, clients) => {
					for client in clients {
						let pair = (sub.clone(), client);
						if !state.account_clients.contains(&pair) {
							state.account_clients.push(pair);
						}
					}
				}
				AccountChange::Forget(sub) => {
					state.account_clients.retain(|(known, _)| known != &sub);
				}
			}
		}
		Ok(())
	}
}
