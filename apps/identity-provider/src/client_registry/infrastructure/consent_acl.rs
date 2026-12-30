//! ACL hacia `consent-and-grants`: le entrega los avisos del ciclo de vida de
//! los clientes (FR-097, FR-098) por su caso de uso en proceso.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::client_registry::application::ports::ConsentNotices;
use crate::client_registry::domain::{ClientId, TrustLevel};
use crate::consent_and_grants::application::{self as consent, LifecycleNotices};
use crate::consent_and_grants::domain::{self as consent_domain, NoticeId, NoticeSource};
use crate::outbox::EventId;
use crate::shared_kernel::DomainError;

/// Espera máxima de un aviso. Es mayor que los 2 segundos de una consulta
/// porque un cliente puede tener muchos *grants*: `consent-and-grants` los
/// cambia por lotes confirmados, y el reintento sigue donde quedó.
pub const CONSENT_NOTICE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct ConsentLifecycleNotices {
	notices: Arc<LifecycleNotices>,
	timeout: Duration,
}

impl ConsentLifecycleNotices {
	pub fn new(notices: Arc<LifecycleNotices>) -> Self {
		Self {
			notices,
			timeout: CONSENT_NOTICE_TIMEOUT,
		}
	}

	/// Otra espera (pruebas).
	pub fn with_timeout(mut self, timeout: Duration) -> Self {
		self.timeout = timeout;
		self
	}

	async fn bounded(
		&self,
		call: impl Future<Output = Result<(), DomainError>>,
	) -> Result<(), DomainError> {
		tokio::time::timeout(self.timeout, call)
			.await
			.unwrap_or_else(|_| {
				Err(DomainError::unavailable(
					"consent-and-grants no respondió a tiempo",
				))
			})
	}
}

fn translate(
	event: &EventId,
	client: &ClientId,
) -> Result<(NoticeId, consent_domain::ClientId), DomainError> {
	let unreadable = |_| DomainError::unavailable("consent-and-grants no entiende el aviso");
	Ok((
		NoticeId::new(NoticeSource::ClientRegistry, event.as_str()).map_err(unreadable)?,
		consent_domain::ClientId::parse(client.as_str()).map_err(unreadable)?,
	))
}

#[async_trait]
impl ConsentNotices for ConsentLifecycleNotices {
	async fn client_revoked(&self, event: &EventId, client: &ClientId) -> Result<(), DomainError> {
		let (notice, client) = translate(event, client)?;
		self.bounded(self.notices.client_revoked(&notice, &client))
			.await
	}

	async fn trust_level_changed(
		&self,
		event: &EventId,
		client: &ClientId,
		level: TrustLevel,
	) -> Result<(), DomainError> {
		let (notice, client) = translate(event, client)?;
		let level = match level {
			TrustLevel::FirstParty => consent::TrustLevel::FirstParty,
			TrustLevel::ThirdParty => consent::TrustLevel::ThirdParty,
		};
		self.bounded(self.notices.trust_level_changed(&notice, &client, level))
			.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::consent_and_grants::application::ports::{Transaction, UnitOfWork};
	use crate::consent_and_grants::infrastructure::SystemClock;
	use crate::consent_and_grants::infrastructure::memory::InMemoryStore;

	/// No responde nunca.
	struct Hung;

	#[async_trait]
	impl UnitOfWork for Hung {
		async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
			std::future::pending().await
		}
	}

	#[async_trait]
	impl consent::ports::ClientDirectory for Hung {
		async fn find(
			&self,
			_: &consent_domain::ClientId,
		) -> Result<Option<consent::ports::Client>, DomainError> {
			Ok(None)
		}
	}

	fn acl(uow: Arc<dyn UnitOfWork>) -> ConsentLifecycleNotices {
		let notices = LifecycleNotices::new(Arc::new(Hung), uow, Arc::new(SystemClock));
		ConsentLifecycleNotices::new(Arc::new(notices)).with_timeout(Duration::from_millis(20))
	}

	// FR-099: sin respuesta no hay confirmación, y el relay no se detiene
	#[tokio::test]
	async fn a_notice_without_an_answer_is_not_confirmed() {
		let event = EventId::generate().unwrap();
		let client = ClientId::parse(&"a".repeat(32)).unwrap();
		let hung = acl(Arc::new(Hung));
		assert!(hung.client_revoked(&event, &client).await.is_err());
		let level = TrustLevel::ThirdParty;
		let changed = hung.trust_level_changed(&event, &client, level).await;
		assert!(changed.is_err());
		let answering = acl(Arc::new(InMemoryStore::new()));
		assert_eq!(answering.client_revoked(&event, &client).await, Ok(()));
		let changed = answering.trust_level_changed(&event, &client, level).await;
		assert_eq!(changed, Ok(()));
	}
}
