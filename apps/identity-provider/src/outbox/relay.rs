//! Relay en proceso: entrega los eventos del *outbox* a los suscriptores
//! (ADR-004). Sin reglas de negocio ni SQL: usa el puerto [`OutboxStore`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::message::EventId;
use super::store::{OutboxStore, PendingMessage, RelayBatch};
use super::subscriber::{SubscriberError, SubscriberRegistry};
use crate::shared_kernel::{DomainError, Timestamp};

/// Primer reintento: 1 segundo (ADR-004).
pub const BACKOFF_INITIAL_SECS: i64 = 1;
/// Tope del intervalo entre reintentos: 5 minutos (ADR-004).
pub const BACKOFF_MAX_SECS: i64 = 300;
/// Cabezas de agregado reclamadas por sondeo.
pub const DEFAULT_BATCH_SIZE: usize = 100;
/// Longitud máxima del motivo guardado de un evento apartado.
const MAX_REASON_CHARS: usize = 500;

/// Fuente de tiempo del relay (en pruebas, un `ManualClock`).
pub type NowFn = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Espera antes del reintento número `attempt` (1, 2, 3, …): 1 s, 2 s, 4 s…
/// duplicando hasta 5 min, sin límite de intentos.
pub fn backoff_secs(attempt: u32) -> i64 {
	let exponent = attempt.saturating_sub(1).min(16);
	BACKOFF_INITIAL_SECS
		.saturating_mul(1_i64 << exponent)
		.min(BACKOFF_MAX_SECS)
}

/// Qué hizo un sondeo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PollReport {
	/// Confirmaciones de suscriptores registradas.
	pub confirmed: usize,
	/// Entregas apartadas por error permanente.
	pub set_aside: usize,
	/// Filas eliminadas (todos los suscriptores vigentes resolvieron).
	pub removed: usize,
	/// Filas que quedan a la espera de un reintento por error transitorio.
	pub retrying: usize,
}

impl PollReport {
	/// ¿Avanzó algo? Entonces conviene sondear de nuevo de inmediato: tras
	/// resolver la cabeza de un agregado aparece la siguiente.
	pub fn progress(&self) -> bool {
		self.confirmed + self.set_aside + self.removed > 0
	}
}

struct Retry {
	attempts: u32,
	retry_at: Timestamp,
}

/// El motor de entrega. Un sondeo ([`OutboxRelay::poll_once`]) reclama las
/// cabezas de agregado con bloqueo, entrega a los suscriptores vigentes y
/// confirma todo en una sola operación del almacén.
pub struct OutboxRelay {
	store: Arc<dyn OutboxStore>,
	subscribers: SubscriberRegistry,
	now: NowFn,
	batch_size: usize,
	/// Reintentos de esta instancia: otra instancia lleva los suyos (la
	/// entrega es al menos una vez; la idempotencia es del suscriptor).
	retries: Mutex<HashMap<EventId, Retry>>,
}

impl OutboxRelay {
	pub fn new(store: Arc<dyn OutboxStore>, subscribers: SubscriberRegistry, now: NowFn) -> Self {
		Self {
			store,
			subscribers,
			now,
			batch_size: DEFAULT_BATCH_SIZE,
			retries: Mutex::new(HashMap::new()),
		}
	}

	pub fn with_batch_size(mut self, batch_size: usize) -> Self {
		self.batch_size = batch_size.max(1);
		self
	}

	/// Un sondeo. Sin suscriptores no toca el almacén: las filas permanecen
	/// pendientes (una fila solo se elimina cuando sus suscriptores
	/// confirman, y sin suscriptores nadie lo hizo).
	///
	/// Si el almacén falla al confirmar el lote, lo entregado se reintentará
	/// en el siguiente sondeo (al menos una vez).
	pub async fn poll_once(&self) -> Result<PollReport, DomainError> {
		let types = self.subscribers.subscribed_types();
		if types.is_empty() {
			return Ok(PollReport::default());
		}
		let now = (self.now)();
		let waiting = self.waiting_ids(now);
		let mut batch = self
			.store
			.begin_batch(&types, &waiting, self.batch_size)
			.await?;
		let heads = batch.messages().to_vec();
		let delivered = self.deliver(batch.as_mut(), &heads, now).await;
		let (mut report, removed, retrying) = match delivered {
			Ok(done) => done,
			Err(error) => {
				// Libera el bloqueo ya: otra instancia no debe esperar a que
				// la conexión se reutilice.
				let _ = batch.rollback().await;
				return Err(error);
			}
		};
		batch.commit().await?;
		report.removed = removed.len();
		report.retrying = retrying.len();
		self.update_retries(now, &heads, &removed, &retrying);
		Ok(report)
	}

	/// Entrega las cabezas a los suscriptores vigentes y anota en el lote lo
	/// que hay que confirmar, apartar o eliminar.
	async fn deliver(
		&self,
		batch: &mut dyn RelayBatch,
		heads: &[PendingMessage],
		now: Timestamp,
	) -> Result<(PollReport, Vec<EventId>, Vec<EventId>), DomainError> {
		let mut report = PollReport::default();
		let mut removed = Vec::new();
		let mut retrying = Vec::new();
		for pending in heads {
			let message = &pending.message;
			let mut unresolved = false;
			for subscriber in self.subscribers.for_type(&message.event_type) {
				let name = subscriber.name();
				if pending.resolved.iter().any(|done| done == name) {
					continue;
				}
				match subscriber.handle(message).await {
					Ok(()) => {
						batch.confirm(&message.event_id, name, now).await?;
						report.confirmed += 1;
					}
					Err(SubscriberError::Permanent(reason)) => {
						let reason: String = reason.chars().take(MAX_REASON_CHARS).collect();
						batch
							.set_aside(&message.event_id, name, &reason, now)
							.await?;
						report.set_aside += 1;
					}
					Err(SubscriberError::Transient(_)) => unresolved = true,
				}
			}
			if unresolved {
				retrying.push(message.event_id.clone());
			} else {
				batch.remove(&message.event_id).await?;
				removed.push(message.event_id.clone());
			}
		}
		Ok((report, removed, retrying))
	}

	/// Filas aún en espera de su plazo de reintento.
	fn waiting_ids(&self, now: Timestamp) -> Vec<EventId> {
		self.retries.lock().map_or_else(
			|_| Vec::new(),
			|retries| {
				retries
					.iter()
					.filter(|(_, retry)| retry.retry_at.is_after(now))
					.map(|(id, _)| id.clone())
					.collect()
			},
		)
	}

	fn update_retries(
		&self,
		now: Timestamp,
		heads: &[PendingMessage],
		removed: &[EventId],
		retrying: &[EventId],
	) {
		let Ok(mut retries) = self.retries.lock() else {
			return;
		};
		for id in removed {
			retries.remove(id);
		}
		for id in retrying {
			let attempts = retries
				.get(id)
				.map_or(1, |retry| retry.attempts.saturating_add(1));
			retries.insert(
				id.clone(),
				Retry {
					attempts,
					retry_at: now.plus_secs(backoff_secs(attempts)),
				},
			);
		}
		// Poda: una fila vencida que no apareció (la resolvió otra instancia)
		// no necesita su estado.
		retries.retain(|id, retry| {
			retry.retry_at.is_after(now) || heads.iter().any(|head| head.message.event_id == *id)
		});
	}
}

#[cfg(test)]
mod tests {
	use std::collections::VecDeque;
	use std::sync::atomic::{AtomicI64, Ordering};

	use async_trait::async_trait;
	use serde_json::json;

	use super::*;
	use crate::outbox::{
		MemoryOutbox, NewOutboxMessage, OutboxMessage, OutboxSubscriber, SubscriberError,
	};

	const T0: i64 = 1_800_000_000;
	const TYPE: &str = "key_revoked";

	/// Reloj manual del relay.
	#[derive(Clone)]
	struct Clock(Arc<AtomicI64>);

	impl Clock {
		fn new() -> Self {
			Self(Arc::new(AtomicI64::new(T0)))
		}
		fn advance(&self, secs: i64) {
			self.0.fetch_add(secs, Ordering::SeqCst);
		}
		fn now_fn(&self) -> NowFn {
			let clock = self.0.clone();
			Arc::new(move || Timestamp::from_epoch_secs(clock.load(Ordering::SeqCst)))
		}
	}

	type Behavior = Box<dyn Fn(&OutboxMessage) -> Result<(), SubscriberError> + Send + Sync>;

	/// Suscriptor guionado que registra las entregas (`aggregate/seq`).
	struct Fake {
		name: String,
		behavior: Mutex<Behavior>,
		calls: Mutex<Vec<String>>,
	}

	impl Fake {
		fn ok(name: &str) -> Arc<Self> {
			Self::with(name, Box::new(|_| Ok(())))
		}

		fn with(name: &str, behavior: Behavior) -> Arc<Self> {
			Arc::new(Self {
				name: name.to_owned(),
				behavior: Mutex::new(behavior),
				calls: Mutex::new(Vec::new()),
			})
		}

		fn set(&self, behavior: Behavior) {
			*self.behavior.lock().unwrap() = behavior;
		}

		fn calls(&self) -> Vec<String> {
			self.calls.lock().unwrap().clone()
		}
	}

	#[async_trait]
	impl OutboxSubscriber for Fake {
		fn name(&self) -> &str {
			&self.name
		}

		async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
			self.calls
				.lock()
				.unwrap()
				.push(format!("{}#{}", message.aggregate_id, message.payload["n"]));
			(self.behavior.lock().unwrap())(message)
		}
	}

	fn transient() -> Behavior {
		Box::new(|_| Err(SubscriberError::Transient("caído".to_owned())))
	}

	fn message(event_type: &str, aggregate: &str, n: i64) -> NewOutboxMessage {
		NewOutboxMessage {
			schema_version: 1,
			event_type: event_type.to_owned(),
			aggregate_type: "key".to_owned(),
			aggregate_id: aggregate.to_owned(),
			payload: json!({"n": n}),
			occurred_at: Timestamp::from_epoch_secs(T0),
		}
	}

	fn enqueue(outbox: &MemoryOutbox, event_type: &str, aggregate: &str, n: i64) -> EventId {
		let id = EventId::generate().unwrap();
		outbox
			.append(id.clone(), message(event_type, aggregate, n))
			.unwrap();
		id
	}

	fn relay(
		outbox: &MemoryOutbox,
		clock: &Clock,
		subscribers: Vec<(&str, Arc<Fake>)>,
	) -> OutboxRelay {
		let mut registry = SubscriberRegistry::new();
		for (event_type, subscriber) in subscribers {
			registry = registry.subscribe(event_type, subscriber);
		}
		OutboxRelay::new(Arc::new(outbox.clone()), registry, clock.now_fn())
	}

	async fn pending_count(outbox: &MemoryOutbox) -> usize {
		outbox.pending().await.unwrap().len()
	}

	// ADR-004: el primer reintento a 1 s, duplicando hasta 5 min
	#[test]
	fn backoff_doubles_from_one_second_up_to_five_minutes() {
		let expected = [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300];
		for (index, secs) in expected.iter().enumerate() {
			assert_eq!(backoff_secs(u32::try_from(index + 1).unwrap()), *secs);
		}
		assert_eq!(backoff_secs(0), 1);
		assert_eq!(backoff_secs(u32::MAX), 300);
	}

	// ADR-004 literal + «suscriptor nuevo recibe las pendientes»: sin
	// suscriptores las filas se conservan y no se consulta el almacén
	#[tokio::test]
	async fn with_no_subscribers_rows_stay_pending() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let r = relay(&outbox, &clock, vec![]);
		assert_eq!(r.poll_once().await.unwrap(), PollReport::default());
		assert_eq!(pending_count(&outbox).await, 1);
	}

	// Un tipo sin suscriptores no se elimina aunque otro tipo sí se entregue
	#[tokio::test]
	async fn rows_of_a_type_without_subscribers_stay_pending() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, "rotation_failed", "kid-a", 1);
		enqueue(&outbox, TYPE, "kid-a", 2);
		let sub = Fake::ok("audit");
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		// el evento sin suscriptores no bloquea al posterior del mismo agregado
		r.poll_once().await.unwrap();
		assert_eq!(sub.calls(), vec!["kid-a#2"]);
		let left = outbox.pending().await.unwrap();
		assert_eq!(left.len(), 1);
		assert_eq!(left[0].message.event_type, "rotation_failed");
	}

	// Una fila se elimina cuando su (único) suscriptor confirma
	#[tokio::test]
	async fn a_confirmed_row_is_removed() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let sub = Fake::ok("audit");
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		let report = r.poll_once().await.unwrap();
		assert_eq!((report.confirmed, report.removed), (1, 1));
		assert_eq!(sub.calls(), vec!["kid-a#1"]);
		assert_eq!(pending_count(&outbox).await, 0);
	}

	// Solo se elimina cuando TODOS los suscriptores confirmaron; el que ya
	// confirmó no recibe de nuevo el evento
	#[tokio::test]
	async fn a_row_is_removed_only_when_every_subscriber_confirmed() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let a = Fake::ok("a");
		let b = Fake::with("b", transient());
		let r = relay(&outbox, &clock, vec![(TYPE, a.clone()), (TYPE, b.clone())]);
		let report = r.poll_once().await.unwrap();
		assert_eq!(
			(report.confirmed, report.removed, report.retrying),
			(1, 0, 1)
		);
		let pending = outbox.pending().await.unwrap();
		assert_eq!(pending.len(), 1);
		assert_eq!(pending[0].resolved, vec!["a"]);
		b.set(Box::new(|_| Ok(())));
		clock.advance(1);
		r.poll_once().await.unwrap();
		assert_eq!(pending_count(&outbox).await, 0);
		assert_eq!(a.calls().len(), 1, "a ya había confirmado");
		assert_eq!(b.calls().len(), 2);
	}

	// ADR-004: reintentos a 1 s duplicando hasta 5 min, sin límite
	#[tokio::test]
	async fn transient_errors_retry_with_exact_exponential_backoff() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let sub = Fake::with("audit", transient());
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		r.poll_once().await.unwrap();
		assert_eq!(sub.calls().len(), 1);
		let mut attempts = 1;
		for expected in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300] {
			// un segundo antes del plazo no se reintenta
			clock.advance(expected - 1);
			let early = r.poll_once().await.unwrap();
			assert_eq!(sub.calls().len(), attempts, "antes de {expected} s");
			assert_eq!(early, PollReport::default());
			// en el plazo exacto sí
			clock.advance(1);
			r.poll_once().await.unwrap();
			attempts += 1;
			assert_eq!(sub.calls().len(), attempts, "a los {expected} s");
		}
		assert_eq!(pending_count(&outbox).await, 1, "nunca se descarta");
	}

	// El éxito tras reintentos elimina la fila y limpia el estado de espera
	#[tokio::test]
	async fn success_after_retries_removes_the_row() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let sub = Fake::with("audit", transient());
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		r.poll_once().await.unwrap();
		sub.set(Box::new(|_| Ok(())));
		clock.advance(1);
		let report = r.poll_once().await.unwrap();
		assert_eq!(report.removed, 1);
		assert_eq!(pending_count(&outbox).await, 0);
		assert!(r.retries.lock().unwrap().is_empty());
	}

	// ADR-004: error permanente => apartado, y continúa con los posteriores
	#[tokio::test]
	async fn a_permanent_error_sets_the_event_aside_and_continues() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		let poisoned = enqueue(&outbox, TYPE, "kid-a", 1);
		enqueue(&outbox, TYPE, "kid-a", 2);
		let sub = Fake::with(
			"audit",
			Box::new(|m| {
				if m.payload["n"] == 1 {
					Err(SubscriberError::Permanent("malformado".to_owned()))
				} else {
					Ok(())
				}
			}),
		);
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		let first = r.poll_once().await.unwrap();
		assert_eq!((first.set_aside, first.removed), (1, 1));
		r.poll_once().await.unwrap();
		assert_eq!(sub.calls(), vec!["kid-a#1", "kid-a#2"]);
		assert_eq!(pending_count(&outbox).await, 0);
		let failed = outbox.failed().await.unwrap();
		assert_eq!(failed.len(), 1);
		assert_eq!(failed[0].event_id, poisoned);
		assert_eq!(failed[0].subscriber, "audit");
		assert_eq!(failed[0].reason, "malformado");
		assert_eq!(failed[0].payload, json!({"n": 1}));
		assert_eq!(failed[0].failed_at.epoch_secs(), T0);
	}

	// El apartado es por suscriptor: el otro suscriptor sí recibe el evento
	#[tokio::test]
	async fn setting_aside_is_per_subscriber() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let bad = Fake::with(
			"bad",
			Box::new(|_| Err(SubscriberError::Permanent("no".to_owned()))),
		);
		let good = Fake::ok("good");
		let r = relay(
			&outbox,
			&clock,
			vec![(TYPE, bad.clone()), (TYPE, good.clone())],
		);
		r.poll_once().await.unwrap();
		assert_eq!(good.calls().len(), 1);
		assert_eq!(pending_count(&outbox).await, 0);
		assert_eq!(outbox.failed().await.unwrap().len(), 1);
	}

	// ADR-004: orden por agregado; un reintento pendiente bloquea los
	// posteriores del mismo agregado pero no los de otro
	#[tokio::test]
	async fn aggregate_order_holds_while_another_aggregate_flows() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		for n in 1..=3 {
			enqueue(&outbox, TYPE, "kid-a", n);
		}
		enqueue(&outbox, TYPE, "kid-b", 1);
		let sub = Fake::ok("audit");
		sub.set(Box::new(|m| {
			if m.aggregate_id == "kid-a" && m.payload["n"] == 1 {
				Err(SubscriberError::Transient("caído".to_owned()))
			} else {
				Ok(())
			}
		}));
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		r.poll_once().await.unwrap();
		r.poll_once().await.unwrap();
		r.poll_once().await.unwrap();
		// kid-a#1 falló una vez; kid-a#2 y #3 esperan; kid-b se entregó
		assert_eq!(sub.calls(), vec!["kid-a#1", "kid-b#1"]);
		sub.set(Box::new(|_| Ok(())));
		clock.advance(1);
		for _ in 0..3 {
			r.poll_once().await.unwrap();
		}
		assert_eq!(
			sub.calls(),
			vec!["kid-a#1", "kid-b#1", "kid-a#1", "kid-a#2", "kid-a#3"]
		);
		assert_eq!(pending_count(&outbox).await, 0);
	}

	// ADR-004: un suscriptor nuevo recibe también las filas pendientes; uno
	// retirado deja de ser requerido para eliminarlas
	#[tokio::test]
	async fn a_new_subscriber_gets_pending_rows_and_a_retired_one_is_not_required() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let a = Fake::ok("a");
		let b = Fake::with("b", transient());
		relay(&outbox, &clock, vec![(TYPE, a.clone()), (TYPE, b.clone())])
			.poll_once()
			.await
			.unwrap();
		assert_eq!(pending_count(&outbox).await, 1);
		// nuevo arranque: b retirado, c nuevo
		let c = Fake::ok("c");
		relay(&outbox, &clock, vec![(TYPE, a.clone()), (TYPE, c.clone())])
			.poll_once()
			.await
			.unwrap();
		assert_eq!(c.calls().len(), 1, "c recibe la fila pendiente");
		assert_eq!(a.calls().len(), 1, "a no la recibe otra vez");
		assert_eq!(pending_count(&outbox).await, 0);
	}

	// Las filas insertadas antes de que exista un suscriptor se entregan
	// cuando se registra
	#[tokio::test]
	async fn rows_written_before_any_subscriber_exists_are_delivered_later() {
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		enqueue(&outbox, TYPE, "kid-a", 2);
		relay(&outbox, &clock, vec![]).poll_once().await.unwrap();
		let sub = Fake::ok("audit");
		let r = relay(&outbox, &clock, vec![(TYPE, sub.clone())]);
		r.poll_once().await.unwrap();
		r.poll_once().await.unwrap();
		assert_eq!(sub.calls(), vec!["kid-a#1", "kid-a#2"]);
		assert_eq!(pending_count(&outbox).await, 0);
	}

	// Dos instancias del relay sobre el mismo outbox: cada evento se entrega
	// a una sola, sin pérdida y en orden por agregado
	#[tokio::test(flavor = "multi_thread")]
	async fn two_relays_do_not_deliver_the_same_head_concurrently() {
		struct Slow {
			seen: Mutex<VecDeque<String>>,
		}
		#[async_trait]
		impl OutboxSubscriber for Slow {
			fn name(&self) -> &str {
				"slow"
			}
			async fn handle(&self, m: &OutboxMessage) -> Result<(), SubscriberError> {
				tokio::task::yield_now().await;
				self.seen
					.lock()
					.unwrap()
					.push_back(format!("{}#{}", m.aggregate_id, m.payload["n"]));
				Ok(())
			}
		}
		let outbox = MemoryOutbox::new();
		let clock = Clock::new();
		for aggregate in ["a", "b", "c"] {
			for n in 1..=4 {
				enqueue(&outbox, TYPE, aggregate, n);
			}
		}
		let slow = Arc::new(Slow {
			seen: Mutex::new(VecDeque::new()),
		});
		let make = || {
			Arc::new(OutboxRelay::new(
				Arc::new(outbox.clone()),
				SubscriberRegistry::new().subscribe(TYPE, slow.clone()),
				clock.now_fn(),
			))
		};
		let (one, two) = (make(), make());
		let drain = |relay: Arc<OutboxRelay>| async move {
			for _ in 0..12 {
				relay.poll_once().await.unwrap();
			}
		};
		tokio::join!(drain(one), drain(two));
		let seen: Vec<String> = slow.seen.lock().unwrap().iter().cloned().collect();
		assert_eq!(seen.len(), 12, "sin duplicados ni pérdidas: {seen:?}");
		for aggregate in ["a", "b", "c"] {
			let order: Vec<&String> = seen
				.iter()
				.filter(|item| item.starts_with(&format!("{aggregate}#")))
				.collect();
			let expected: Vec<String> = (1..=4).map(|n| format!("{aggregate}#{n}")).collect();
			assert_eq!(order, expected.iter().collect::<Vec<_>>());
		}
		assert_eq!(pending_count(&outbox).await, 0);
	}

	// Un lote soltado sin confirmar libera lo reclamado
	#[tokio::test]
	async fn a_dropped_batch_releases_its_claims() {
		let outbox = MemoryOutbox::new();
		enqueue(&outbox, TYPE, "kid-a", 1);
		let types = vec![TYPE.to_owned()];
		let first = outbox.begin_batch(&types, &[], 10).await.unwrap();
		assert_eq!(first.messages().len(), 1);
		let second = outbox.begin_batch(&types, &[], 10).await.unwrap();
		assert!(second.messages().is_empty(), "SKIP LOCKED");
		drop(first);
		let third = outbox.begin_batch(&types, &[], 10).await.unwrap();
		assert_eq!(third.messages().len(), 1);
	}
}
