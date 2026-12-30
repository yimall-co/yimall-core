//! The applications a user gave access to (US-008): only their own (FR-030).

use std::sync::Arc;

use super::ApiError;
use super::api_error::page_number;
use super::ports::{
	AccessControl, Client, ClientDirectory, Clock, GrantFilter, GrantQueries, Page, UnitOfWork,
};
use super::revocation::revoke_grant;
use crate::consent_and_grants::domain::{
	Actor, ClientId, Grant, GrantKey, RequestContext, RevocationCause,
};
use crate::shared_kernel::DomainError;

/// A grant with how its client presents itself today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantView {
	pub grant: Grant,
	pub client_name: Option<String>,
	pub logo_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantsPage {
	pub page: u32,
	pub grants: Vec<GrantView>,
	pub has_more: bool,
}

/// Adds the name and the logo of each client.
pub(super) async fn present(
	clients: &dyn ClientDirectory,
	page: u32,
	found: Page<Grant>,
) -> Result<GrantsPage, DomainError> {
	let ids: Vec<ClientId> = found
		.items
		.iter()
		.map(|grant| grant.key().client_id.clone())
		.collect();
	let clients = clients.find_all(&ids).await?;
	Ok(GrantsPage {
		page,
		has_more: found.has_more,
		grants: found
			.items
			.into_iter()
			.zip(clients)
			.map(|(grant, client)| {
				let (client_name, logo_uri) = client
					.map(|Client { name, logo_uri, .. }| (name, logo_uri))
					.unwrap_or_default();
				GrantView {
					grant,
					client_name,
					logo_uri,
				}
			})
			.collect(),
	})
}

pub struct UserGrantsPorts {
	pub access: Arc<dyn AccessControl>,
	pub clients: Arc<dyn ClientDirectory>,
	pub grants: Arc<dyn GrantQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
}

/// Every operation authenticates before it looks at anything else.
pub struct UserGrants {
	ports: UserGrantsPorts,
}

impl UserGrants {
	pub fn new(ports: UserGrantsPorts) -> Self {
		Self { ports }
	}

	/// FR-026.
	pub async fn list(
		&self,
		authorization: Option<&str>,
		page: Option<&str>,
	) -> Result<GrantsPage, ApiError> {
		let sub = self.ports.access.user(authorization).await?;
		let page = page_number(page)?;
		let filter = GrantFilter {
			sub: Some(sub),
			client_id: None,
		};
		let found = self.ports.grants.list(&filter, page).await?;
		Ok(present(self.ports.clients.as_ref(), page, found).await?)
	}

	/// FR-028, FR-029.
	pub async fn revoke(
		&self,
		authorization: Option<&str>,
		client_id: &str,
		context: &RequestContext,
	) -> Result<(), ApiError> {
		let sub = self.ports.access.user(authorization).await?;
		// A text that is no `client_id` has no grant.
		let client_id = ClientId::parse(client_id).map_err(|_| ApiError::NotFound)?;
		let revoked = revoke_grant(
			self.ports.uow.as_ref(),
			self.ports.clock.as_ref(),
			&GrantKey::new(sub.clone(), client_id),
			(RevocationCause::User, Actor::User(sub)),
			context,
		)
		.await?;
		revoked.then_some(()).ok_or(ApiError::NotFound)
	}
}
