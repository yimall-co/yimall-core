//! `client-registry` (`internal_lookup`): the client as it is now.

use std::sync::Arc;

use async_trait::async_trait;

use crate::client_registry::application::LookupClient;
use crate::client_registry::application::queries::ClientDetail;
use crate::client_registry::domain::{ClientStatus, TrustLevel};
use crate::consent_and_grants::application::ports::{Client, ClientDirectory};
use crate::consent_and_grants::domain::{ClientId, Scope};
use crate::shared_kernel::DomainError;

pub struct ClientRegistryDirectory(Arc<LookupClient>);

impl ClientRegistryDirectory {
	pub fn new(lookup: Arc<LookupClient>) -> Self {
		Self(lookup)
	}
}

/// A value this context does not understand fails closed.
fn translate(detail: ClientDetail) -> Result<Client, DomainError> {
	let unreadable =
		|_| DomainError::unavailable("client-registry returned a client that cannot be read");
	let metadata = detail.metadata;
	Ok(Client {
		client_id: ClientId::parse(detail.client_id.as_str()).map_err(unreadable)?,
		active: detail.status == ClientStatus::Active,
		first_party: detail.trust_level == TrustLevel::FirstParty,
		scopes: metadata
			.scope
			.split_whitespace()
			.map(Scope::parse)
			.collect::<Result<_, _>>()
			.map_err(unreadable)?,
		name: metadata.client_name,
		logo_uri: metadata.logo_uri,
		client_uri: metadata.client_uri,
		policy_uri: metadata.policy_uri,
		tos_uri: metadata.tos_uri,
	})
}

#[async_trait]
impl ClientDirectory for ClientRegistryDirectory {
	async fn find(&self, client_id: &ClientId) -> Result<Option<Client>, DomainError> {
		match self.0.handle(client_id.as_str()).await {
			Ok(detail) => translate(detail).map(Some),
			Err(DomainError::NotFound { .. }) => Ok(None),
			Err(_) => Err(DomainError::unavailable("client-registry did not answer")),
		}
	}
}
