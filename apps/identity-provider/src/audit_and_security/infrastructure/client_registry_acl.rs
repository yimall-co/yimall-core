//! Anti-corruption layer over `client-registry`: which client may hold a stream
//! (BR-012, FR-037): confidential and active, first or third party.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{ClientEligibility, EligibilityError};
use crate::audit_and_security::domain::ClientId;
use crate::client_registry::application::LookupClient;
use crate::client_registry::domain::ClientStatus;
use crate::shared_kernel::DomainError;

/// Deadline of the query (FR-083).
const TIMEOUT: Duration = Duration::from_secs(2);

pub struct RegistryClientEligibility {
	lookup: Arc<LookupClient>,
}

impl RegistryClientEligibility {
	pub fn new(lookup: Arc<LookupClient>) -> Self {
		Self { lookup }
	}
}

#[async_trait]
impl ClientEligibility for RegistryClientEligibility {
	async fn check(&self, client_id: &ClientId) -> Result<(), EligibilityError> {
		let found = tokio::time::timeout(TIMEOUT, self.lookup.handle(client_id.as_str()))
			.await
			.map_err(|_| EligibilityError::Unavailable)?;
		match found {
			Ok(client)
				if client.status == ClientStatus::Active
					&& client.metadata.token_endpoint_auth_method != "none" =>
			{
				Ok(())
			}
			Ok(_) | Err(DomainError::NotFound { .. }) => Err(EligibilityError::Ineligible),
			Err(_) => Err(EligibilityError::Unavailable),
		}
	}
}
