//! Puertos de almacenamiento del *outbox* de un contexto.

use async_trait::async_trait;
use serde_json::Value;

use super::message::{EventId, NewOutboxMessage, OutboxMessage};
use crate::shared_kernel::{DomainError, Timestamp};

/// Escritura del *outbox* **dentro de la transacción local** del contexto
/// (ADR-004): el evento queda confirmado junto con el cambio del agregado y
/// la auditoría local, o no queda. El adaptador asigna el identificador único
/// del evento y su orden.
#[async_trait]
pub trait OutboxWriter: Send {
	async fn enqueue(&mut self, message: NewOutboxMessage) -> Result<EventId, DomainError>;
}

/// Un evento pendiente con los suscriptores que ya lo resolvieron (confirmaron
/// o lo apartaron).
#[derive(Debug, Clone, PartialEq)]
pub struct PendingMessage {
	pub message: OutboxMessage,
	pub resolved: Vec<String>,
}

/// Evento apartado a la tabla de eventos fallidos por un error permanente de
/// un suscriptor.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedEvent {
	pub event_id: EventId,
	pub subscriber: String,
	pub schema_version: u16,
	pub event_type: String,
	pub aggregate_type: String,
	pub aggregate_id: String,
	pub payload: Value,
	pub occurred_at: Timestamp,
	pub reason: String,
	pub failed_at: Timestamp,
}

/// Lado del relay sobre las tablas del contexto que publica.
#[async_trait]
pub trait OutboxStore: Send + Sync {
	/// Abre un lote de entrega: reclama, **con bloqueo exclusivo** (en
	/// PostgreSQL `FOR UPDATE SKIP LOCKED`, ADR-002: solo en la transacción
	/// de escritura del relay), hasta `limit` eventos **cabeza de agregado**:
	/// el más antiguo pendiente de cada agregado entre los de los tipos
	/// `event_types`, salvo los `exclude` (en espera de reintento). Otra
	/// instancia no recibe los eventos ya reclamados y, como solo se entrega
	/// la cabeza, tampoco los posteriores del mismo agregado: el orden por
	/// agregado se conserva entre instancias. Sin tipos no hace nada.
	async fn begin_batch(
		&self,
		event_types: &[String],
		exclude: &[EventId],
		limit: usize,
	) -> Result<Box<dyn RelayBatch + '_>, DomainError>;

	/// Todos los eventos pendientes por orden de inserción (inspección y
	/// pruebas; sin bloqueo).
	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError>;

	/// Los eventos apartados, por orden de apartado (inspección y pruebas).
	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError>;
}

/// Lote reclamado. Todo lo escrito se confirma de una vez en `commit`; soltarlo
/// sin confirmar lo descarta y libera el bloqueo.
#[async_trait]
pub trait RelayBatch: Send {
	/// Las cabezas reclamadas, por orden de inserción.
	fn messages(&self) -> &[PendingMessage];

	/// Registra la confirmación de recepción de un suscriptor.
	async fn confirm(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		at: Timestamp,
	) -> Result<(), DomainError>;

	/// Aparta el evento para ese suscriptor (error permanente): lo guarda en
	/// los eventos fallidos con el motivo y lo cuenta como resuelto para él.
	async fn set_aside(
		&mut self,
		event_id: &EventId,
		subscriber: &str,
		reason: &str,
		at: Timestamp,
	) -> Result<(), DomainError>;

	/// Elimina la fila (y sus confirmaciones): todos los suscriptores
	/// vigentes la resolvieron.
	async fn remove(&mut self, event_id: &EventId) -> Result<(), DomainError>;

	async fn commit(self: Box<Self>) -> Result<(), DomainError>;

	/// Descarta lo escrito y libera el bloqueo **de inmediato**. Soltar el
	/// lote también lo descarta, pero en PostgreSQL el `ROLLBACK` de una
	/// transacción soltada puede tardar hasta que su conexión se reutilice:
	/// el relay llama siempre a `rollback` en sus rutas de error.
	async fn rollback(self: Box<Self>) -> Result<(), DomainError> {
		Ok(())
	}
}
