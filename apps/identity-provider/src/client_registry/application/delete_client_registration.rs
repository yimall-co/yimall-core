//! Caso de uso: eliminar el propio registro (RFC 7592, sección 2.3).

use std::fmt;
use std::sync::Arc;

use super::ports::{Clock, DomainEvent, EventPublisher, SecretHasher, UnitOfWork};
use super::support::{Redacted, authorize_client, bearer_hash, publish_after_commit, record_audit};
use crate::shared_kernel::DomainError;

/// Eliminación desde el endpoint de configuración del cliente.
#[derive(Clone, Copy)]
pub struct DeleteClientRegistrationCommand<'a> {
	/// `client_id` de la ruta, sin validar (FR-067).
	pub client_id: &'a str,
	/// Registration access token presentado, si lo hay.
	pub bearer_token: Option<&'a str>,
}

/// El token Bearer no se imprime (NFR-003).
impl fmt::Debug for DeleteClientRegistrationCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("DeleteClientRegistrationCommand")
			.field("client_id", &self.client_id)
			.field("bearer_token", &self.bearer_token.map(|_| Redacted))
			.finish()
	}
}

/// El cliente elimina su registro: queda revocado y su registration access
/// token deja de valer (FR-065, FR-066, BR-009). El cliente se conserva
/// (BR-010). La autorización se decide dentro de la transacción que aplica
/// el cambio.
pub struct DeleteClientRegistration {
	uow: Arc<dyn UnitOfWork>,
	hasher: Arc<dyn SecretHasher>,
	clock: Arc<dyn Clock>,
	publisher: Arc<dyn EventPublisher>,
}

impl DeleteClientRegistration {
	pub fn new(
		uow: Arc<dyn UnitOfWork>,
		hasher: Arc<dyn SecretHasher>,
		clock: Arc<dyn Clock>,
		publisher: Arc<dyn EventPublisher>,
	) -> Self {
		Self {
			uow,
			hasher,
			clock,
			publisher,
		}
	}

	pub async fn handle(
		&self,
		command: DeleteClientRegistrationCommand<'_>,
	) -> Result<(), DomainError> {
		let token = bearer_hash(self.hasher.as_ref(), command.bearer_token)?;
		let mut tx = self.uow.begin().await?;
		let mut client = authorize_client(&mut *tx, command.client_id, &token).await?;
		client.delete_by_client(self.clock.now())?;
		let events: Vec<DomainEvent> = client
			.pull_events()
			.into_iter()
			.map(DomainEvent::from)
			.collect();
		tx.clients().save(&client).await?;
		record_audit(&mut *tx, &events).await?;
		tx.commit().await?;
		publish_after_commit(self.publisher.as_ref(), &events);
		Ok(())
	}
}
