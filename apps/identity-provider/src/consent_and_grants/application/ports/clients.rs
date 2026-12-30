//! `client-registry`: the client as it is right now, never cached (FR-044).

use std::collections::BTreeSet;

use async_trait::async_trait;

use crate::consent_and_grants::domain::{ClientId, Scope};
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
	pub client_id: ClientId,
	pub active: bool,
	/// Trust level `propio`: it does not ask for consent (BR-002).
	pub first_party: bool,
	pub scopes: BTreeSet<Scope>,
	pub name: Option<String>,
	pub logo_uri: Option<String>,
	pub client_uri: Option<String>,
	pub policy_uri: Option<String>,
	pub tos_uri: Option<String>,
}

#[async_trait]
pub trait ClientDirectory: Send + Sync {
	/// `None` if it does not exist.
	async fn find(&self, client_id: &ClientId) -> Result<Option<Client>, DomainError>;

	/// The clients of a page of grants, in the same order.
	async fn find_all(&self, client_ids: &[ClientId]) -> Result<Vec<Option<Client>>, DomainError> {
		let mut found = Vec::with_capacity(client_ids.len());
		for client_id in client_ids {
			found.push(self.find(client_id).await?);
		}
		Ok(found)
	}
}
