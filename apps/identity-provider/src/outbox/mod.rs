//! Transactional Outbox genérico con relay en proceso (ADR-004).
//!
//! Módulo transversal **sin tablas ni ORM**: define los contratos y el
//! motor de entrega que cualquier *Bounded Context* reutiliza. Cada contexto
//! es dueño de su propio *outbox* (ADR-002) y aporta solo dos adaptadores en
//! su `infrastructure`:
//!
//! - un [`OutboxWriter`] dentro de su transacción local, para insertar el
//!   evento junto con el cambio del agregado y la auditoría local;
//! - un [`OutboxStore`] sobre sus propias tablas (outbox, confirmaciones por
//!   suscriptor y eventos fallidos), que el [`OutboxRelay`] usa para entregar.
//!
//! Garantías (ADR-004): entrega al menos una vez; orden por agregado entre
//! los eventos entregados; reintentos a 1 s duplicando hasta 5 min, sin
//! límite para errores transitorios; un error permanente aparta el evento
//! del suscriptor y continúa con los posteriores; los suscriptores se
//! registran de forma estática en código, por tipo de evento
//! ([`SubscriberRegistry`]).
//!
//! La idempotencia (descartar duplicados por [`EventId`]) es responsabilidad
//! de cada suscriptor y se registra en el esquema de **su** contexto.

mod memory;
mod message;
mod relay;
mod store;
mod subscriber;
mod task;

pub use memory::MemoryOutbox;
pub use message::{EventId, NewOutboxMessage, OutboxMessage};
pub use relay::{
	BACKOFF_INITIAL_SECS, BACKOFF_MAX_SECS, DEFAULT_BATCH_SIZE, NowFn, OutboxRelay, PollReport,
	backoff_secs,
};
pub use store::{FailedEvent, OutboxStore, OutboxWriter, PendingMessage, RelayBatch};
pub use subscriber::{OutboxSubscriber, SubscriberError, SubscriberRegistry};
pub use task::{DEFAULT_POLL_INTERVAL, RelayHandle, spawn_relay};
