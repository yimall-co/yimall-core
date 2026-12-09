//! Puerto de escritura de las alertas.

use async_trait::async_trait;

use super::{Alert, AlertSubject, DetectionType};
use crate::shared_kernel::{DomainError, Timestamp};

/// Escritura de alertas dentro de una transacción. Las alertas son
/// inmutables y permanentes: el puerto solo inserta y consulta la última
/// (FR-016).
#[async_trait]
pub trait AlertRepository: Send {
	/// Instante de la última alerta del mismo tipo y sujeto, para la
	/// deduplicación (FR-014). **Serializa** a los evaluadores concurrentes
	/// de ese tipo y sujeto hasta que termine la transacción, de modo que
	/// dos ingestas simultáneas no creen dos alertas dentro de la misma
	/// ventana.
	async fn lock_latest_raised_at(
		&mut self,
		detection: DetectionType,
		subject: &AlertSubject,
	) -> Result<Option<Timestamp>, DomainError>;

	/// Guarda la alerta.
	async fn insert(&mut self, alert: &Alert) -> Result<(), DomainError>;
}
