//! Lectura de eventos ya guardados por una clave explícita de la carga
//! (FR-053: revocación de `authorization` del mismo cambio de contraseña).

use async_trait::async_trait;

use crate::audit_and_security::domain::{CentralEvent, EventType, OriginContext};
use crate::shared_kernel::DomainError;

/// Eventos de la copia central que ven también lo escrito en la transacción.
#[async_trait]
pub trait CorrelatedEventReader: Send {
	/// Los eventos del `origin` de alguno de los `types` cuya carga trae
	/// `correlation_id` igual al dado (clave de primer nivel).
	async fn with_correlation(
		&mut self,
		origin: OriginContext,
		types: &[EventType],
		correlation_id: &str,
	) -> Result<Vec<CentralEvent>, DomainError>;
}
