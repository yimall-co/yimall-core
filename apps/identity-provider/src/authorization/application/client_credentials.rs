//! The `client_credentials` grant (US-011).

use std::sync::Arc;

use async_trait::async_trait;

use super::code_exchange::rejection;
use super::ports::{AuthMethod, ClientDirectory, Clock, RegisteredClient, UnitOfWork};
use super::{
	GrantError, GrantHandler, GrantRequest, TokenGrant, TokenIssuer, TokenResponse, record,
};
use crate::authorization::domain::{
	AccessTokenOrigin, ProtocolError, RejectionReason, RequestedClaims, ResourceCatalog, Scope,
	ScopeSet,
};

/// The only scope of a client of the open registration (FR-145).
const SSF_MANAGE: &str = "ssf.manage";

/// The scopes that only make sense with a user (decision D-04).
const USER_SCOPES: [&str; 4] = [
	Scope::OPENID,
	Scope::PROFILE,
	Scope::EMAIL,
	Scope::OFFLINE_ACCESS,
];

pub struct ClientCredentialsPorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
	pub catalog: Arc<ResourceCatalog>,
	pub issuer: Arc<TokenIssuer>,
}

pub struct ClientCredentialsGrant {
	ports: ClientCredentialsPorts,
}

impl ClientCredentialsGrant {
	pub fn new(ports: ClientCredentialsPorts) -> Self {
		Self { ports }
	}
}

#[async_trait]
impl GrantHandler for ClientCredentialsGrant {
	async fn handle(&self, request: GrantRequest<'_>) -> Result<TokenResponse, GrantError> {
		// FR-070.
		if request.client.auth_method == AuthMethod::None {
			return Err(ProtocolError::UnauthorizedClient.into());
		}
		let mut tx = self.ports.uow.begin().await?;
		// No row to lock: only this holds back a bulk revocation (D-13).
		tx.lock_issuance(&request.client.client_id, None, None)
			.await?;
		// Read before the client: a suspension that happens later marks what is
		// issued now as revoked (decision D-05).
		let now = self.ports.clock.now();
		let client = self
			.ports
			.clients
			.find(request.client.client_id.as_str())
			.await?
			.filter(RegisteredClient::is_active);
		let Some(client) = client else {
			let reason = RejectionReason::ClientAuthenticationFailed;
			record(tx.as_mut(), &rejection(reason, &request, now)).await?;
			tx.commit().await?;
			return Err(ProtocolError::InvalidClient.into());
		};
		let scopes = granted_scopes(&client, request.form.get("scope"))?;
		let resources = self.ports.catalog.resolve(
			&request
				.form
				.all("resource")
				.into_iter()
				.map(str::to_owned)
				.collect::<Vec<_>>(),
		)?;
		let claims = RequestedClaims::default();
		let grant = TokenGrant {
			client: &client,
			scopes: &scopes,
			resources: &resources,
			claims: &claims,
			origin: AccessTokenOrigin::ClientCredentials,
			user: None,
		};
		let issued = self
			.ports
			.issuer
			.issue(tx.as_mut(), grant, now, request.context)
			.await?;
		tx.commit().await?;
		Ok(TokenResponse {
			access_token: issued.access_token,
			expires_in: issued.expires_in,
			scope: scopes.to_string(),
			// FR-071, BR-007.
			id_token: None,
			refresh_token: None,
		})
	}
}

/// The requested scopes the client has registered, or all of them without
/// `scope`, never the ones of a user (decision D-04). A client of the open
/// registration may only ask for and get `ssf.manage` (FR-145).
fn granted_scopes(
	client: &RegisteredClient,
	requested: Option<&str>,
) -> Result<ScopeSet, ProtocolError> {
	let requested = requested
		.map(ScopeSet::parse)
		.transpose()
		.map_err(|_| ProtocolError::InvalidScope)?;
	let allowed = |scope: &str| !client.open_registration || scope == SSF_MANAGE;
	if requested
		.as_ref()
		.is_some_and(|asked| !asked.iter().all(|scope| allowed(scope.as_str())))
	{
		return Err(ProtocolError::InvalidScope);
	}
	let registered = ScopeSet::new(
		client
			.scopes
			.iter()
			.filter(|scope| !USER_SCOPES.contains(&scope.as_str()) && allowed(scope.as_str()))
			.cloned(),
	);
	ScopeSet::resolve(requested.as_ref(), &registered)
}
