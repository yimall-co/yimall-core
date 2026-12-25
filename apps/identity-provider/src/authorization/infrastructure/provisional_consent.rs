//! **Provisional** adapter of `consent-and-grants` (decision D-03): that
//! context does not exist yet. A non active client is `cliente_no_activo`, a
//! first party client is granted all it asks without a screen (its FR-002) and
//! a third party one gets `temporarily_unavailable`: nothing is granted that
//! nobody consented. Replace it with the real adapter.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::ports::{
	ClientDirectory, ClientTrust, ConsentDecision, ConsentQuery, ConsentResult, ConsentService,
	Consented,
};
use crate::authorization::domain::PendingRequestId;
use crate::shared_kernel::DomainError;

pub struct ProvisionalConsent(Arc<dyn ClientDirectory>);

impl ProvisionalConsent {
	pub fn new(clients: Arc<dyn ClientDirectory>) -> Self {
		Self(clients)
	}
}

#[async_trait]
impl ConsentService for ProvisionalConsent {
	async fn decide(&self, query: &ConsentQuery) -> Result<ConsentDecision, DomainError> {
		let client = self.0.find(query.client_id.as_str()).await?;
		let Some(client) = client.filter(|client| client.is_active()) else {
			return Ok(ConsentDecision::ClientNotActive);
		};
		match client.trust {
			ClientTrust::FirstParty => Ok(ConsentDecision::Granted(Consented {
				scopes: query.scopes.clone(),
				claims: query.claims.clone(),
			})),
			ClientTrust::ThirdParty => Err(DomainError::unavailable(
				"consent-and-grants does not exist yet",
			)),
		}
	}

	/// There is no screen, so there is never a result to read.
	async fn result(&self, _: &PendingRequestId) -> Result<ConsentResult, DomainError> {
		Ok(ConsentResult::NotFound)
	}

	/// Never used: this adapter does not ask for a screen.
	fn screen_location(&self, id: &PendingRequestId) -> String {
		format!("/consent/requests/{}", id.expose())
	}
}
