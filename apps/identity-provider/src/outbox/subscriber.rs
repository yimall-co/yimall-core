//! Puerto del suscriptor y registro estático por tipo de evento (ADR-004).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use thiserror::Error;

use super::message::OutboxMessage;

/// Resultado fallido de una entrega. El suscriptor distingue los dos casos:
/// el relay reintenta el transitorio sin límite y aparta el permanente.
///
/// El texto es del suscriptor y se guarda tal cual como motivo del evento
/// apartado: no debe incluir secretos ni la carga del evento.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SubscriberError {
	/// Puede resolverse reintentando (el suscriptor o su almacenamiento no
	/// responden): el relay reintenta con retroceso exponencial.
	#[error("error transitorio del suscriptor: {0}")]
	Transient(String),
	/// El evento no es procesable por este suscriptor: se aparta a la tabla
	/// de eventos fallidos y no bloquea los posteriores del agregado.
	#[error("evento no procesable por el suscriptor: {0}")]
	Permanent(String),
}

/// Suscriptor en proceso de un tipo de evento.
///
/// # Idempotencia (obligatoria)
///
/// La entrega es **al menos una vez**: el mismo evento puede llegar más de
/// una vez (reinicios, confirmación perdida, varias instancias). Cada
/// suscriptor debe descartar los duplicados por [`OutboxMessage::event_id`],
/// registrando los identificadores ya procesados en el esquema de **su**
/// contexto (no en el del que publica; ADR-004, ADR-002) y, idealmente, en la
/// misma transacción que sus efectos. Devolver `Ok(())` ante un duplicado.
#[async_trait]
pub trait OutboxSubscriber: Send + Sync {
	/// Nombre estable y único del suscriptor: identifica sus confirmaciones
	/// en el *outbox*. Cambiarlo lo convierte en un suscriptor nuevo (recibe
	/// de nuevo las filas pendientes).
	fn name(&self) -> &str;

	/// Procesa el evento. `Ok(())` es la confirmación de recepción.
	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError>;
}

/// Suscriptores registrados de forma estática en código, al arranque, por
/// tipo de evento (ADR-004). Un registro vacío es válido: las filas de un
/// tipo sin suscriptores permanecen pendientes hasta que alguno se registre.
#[derive(Clone, Default)]
pub struct SubscriberRegistry {
	by_type: HashMap<String, Vec<Arc<dyn OutboxSubscriber>>>,
}

impl SubscriberRegistry {
	pub fn new() -> Self {
		Self::default()
	}

	/// Registra un suscriptor para un tipo de evento. Dos suscriptores del
	/// mismo tipo con el mismo nombre contarían como uno solo: el segundo se
	/// ignora.
	pub fn subscribe(
		mut self,
		event_type: impl Into<String>,
		subscriber: Arc<dyn OutboxSubscriber>,
	) -> Self {
		let list = self.by_type.entry(event_type.into()).or_default();
		if !list.iter().any(|known| known.name() == subscriber.name()) {
			list.push(subscriber);
		}
		self
	}

	/// Suscriptores vigentes de un tipo de evento.
	pub fn for_type(&self, event_type: &str) -> &[Arc<dyn OutboxSubscriber>] {
		self.by_type.get(event_type).map_or(&[], Vec::as_slice)
	}

	/// Tipos de evento con al menos un suscriptor, ordenados.
	pub fn subscribed_types(&self) -> Vec<String> {
		let mut types: Vec<String> = self
			.by_type
			.iter()
			.filter(|(_, subscribers)| !subscribers.is_empty())
			.map(|(event_type, _)| event_type.clone())
			.collect();
		types.sort();
		types
	}

	pub fn is_empty(&self) -> bool {
		self.subscribed_types().is_empty()
	}
}

impl std::fmt::Debug for SubscriberRegistry {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		let mut map = f.debug_map();
		for (event_type, subscribers) in &self.by_type {
			let names: Vec<&str> = subscribers.iter().map(|s| s.name()).collect();
			map.entry(event_type, &names);
		}
		map.finish()
	}
}
