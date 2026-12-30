//! ACL hacia `consent-and-grants`: avisos del ciclo de vida de un cliente
//! (FR-097, FR-098).

use async_trait::async_trait;

use crate::client_registry::domain::{ClientId, TrustLevel};
use crate::outbox::EventId;
use crate::shared_kernel::DomainError;

/// `Ok(())` es la confirmación del aviso; con un error se reintenta (FR-099).
/// La entrega es al menos una vez: `event` identifica los repetidos.
///
/// Quien lo implemente debe limitar la espera de cada llamada: el relay
/// entrega en serie, y una llamada colgada detendría todo el *outbox*.
#[async_trait]
pub trait ConsentNotices: Send + Sync {
	/// El cliente quedó revocado, por el administrador o por eliminarse él
	/// mismo (FR-097).
	async fn client_revoked(&self, event: &EventId, client: &ClientId) -> Result<(), DomainError>;

	/// El cliente cambió de nivel de confianza; `level` es el nuevo (FR-098).
	async fn trust_level_changed(
		&self,
		event: &EventId,
		client: &ClientId,
		level: TrustLevel,
	) -> Result<(), DomainError>;
}
