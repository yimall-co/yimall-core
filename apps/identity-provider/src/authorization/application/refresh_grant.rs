//! The `refresh_token` grant (US-010).

use std::sync::Arc;

use async_trait::async_trait;

use super::code_exchange::rejection;
use super::ports::{
	AccountDirectory, ClientDirectory, Clock, Entropy, RegisteredClient, TokenQueries, Transaction,
	UnitOfWork, random,
};
use super::{
	GrantError, GrantHandler, GrantRequest, TokenGrant, TokenIssuer, TokenResponse, UserGrant,
	record, record_issued, revoke_scope,
};
use crate::authorization::domain::{
	AccessTokenOrigin, FamilyId, ProtocolError, RefreshError, RefreshTokenValue, RejectionReason,
	RevocationCause, RevocationScope, ScopeSet,
};
use crate::shared_kernel::{DomainError, Timestamp};

pub struct RefreshGrantPorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub accounts: Arc<dyn AccountDirectory>,
	pub tokens: Arc<dyn TokenQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
	pub entropy: Arc<dyn Entropy>,
	pub issuer: Arc<TokenIssuer>,
}

pub struct RefreshGrant {
	ports: RefreshGrantPorts,
}

impl RefreshGrant {
	pub fn new(ports: RefreshGrantPorts) -> Self {
		Self { ports }
	}

	/// Commits what the reuse of a rotated token leaves behind: the family and
	/// its access tokens revoked, audited and published (FR-064, FR-117).
	async fn refuse_reuse(
		&self,
		mut tx: Box<dyn Transaction + '_>,
		family: FamilyId,
		request: &GrantRequest<'_>,
		now: Timestamp,
	) -> Result<(), DomainError> {
		revoke_scope(
			tx.as_mut(),
			&RevocationScope::Family(family),
			RevocationCause::RefreshTokenReuse,
			now,
			request.context,
		)
		.await?;
		let event = rejection(RejectionReason::RefreshReuse, request, now);
		record(tx.as_mut(), &event).await?;
		tx.commit().await
	}
}

#[async_trait]
impl GrantHandler for RefreshGrant {
	/// One transaction: the rotation, the tokens, the audit trail and the
	/// outbox commit together or not at all. A reuse commits its revocation
	/// before answering the error.
	async fn handle(&self, request: GrantRequest<'_>) -> Result<TokenResponse, GrantError> {
		let presented = request
			.form
			.get("refresh_token")
			.ok_or(ProtocolError::InvalidRequest)?;
		let invalid = GrantError::Refused(ProtocolError::InvalidGrant);
		let Some(presented) = RefreshTokenValue::parse(presented) else {
			return Err(invalid);
		};
		let hash = presented.hash();
		// Its links never change: read them to lock before any row lock (D-13).
		let Some(owner) = self.ports.tokens.family_of_token(&hash).await? else {
			return Err(invalid);
		};
		let owner = &owner.data().family;
		let mut tx = self.ports.uow.begin().await?;
		tx.lock_issuance(
			&owner.client_id,
			Some(&owner.authentication.sub),
			Some(&owner.authentication.sid),
		)
		.await?;
		let Some(mut family) = tx
			.refresh_families()
			.find_by_token_for_update(&hash)
			.await?
		else {
			return Err(invalid);
		};
		// Read before the client: a suspension that happens later marks what is
		// issued now as revoked (decision D-05).
		let now = self.ports.clock.now();
		let client = self
			.ports
			.clients
			.find(request.client.client_id.as_str())
			.await?
			.filter(RegisteredClient::is_active);
		let presenter = client.as_ref().unwrap_or(request.client);
		// An unreadable `scope` becomes the empty one, which is refused after
		// the reuse of the token is looked at.
		let requested = request
			.form
			.get("scope")
			.map(|raw| ScopeSet::parse(raw).unwrap_or_default());
		let next = RefreshTokenValue::from_entropy(random(self.ports.entropy.as_ref())?);
		let rotation = family.rotate(
			&hash,
			&presenter.client_id,
			requested.as_ref(),
			next.hash(),
			presenter.tokens_invalid_before,
			now,
		);
		let scopes = match rotation {
			Ok(scopes) => scopes,
			Err(RefreshError::Reused) => {
				let id = family.data().family.id.clone();
				self.refuse_reuse(tx, id, &request, now).await?;
				return Err(invalid);
			}
			Err(RefreshError::ScopeExceeded) => {
				return Err(ProtocolError::InvalidScope.into());
			}
			Err(RefreshError::ClientMismatch | RefreshError::Revoked | RefreshError::Expired) => {
				return Err(invalid);
			}
		};
		let Some(client) = client else {
			return Err(invalid);
		};
		let data = &family.data().family;
		// FR-128, FR-129. Asked once: each query is audited by its owner.
		let account = self.ports.accounts.find(&data.authentication.sub).await?;
		let Some(account) = account.filter(|account| account.is_active()) else {
			return Err(invalid);
		};
		let resources = data.resources.narrow(
			&request
				.form
				.all("resource")
				.into_iter()
				.map(str::to_owned)
				.collect::<Vec<_>>(),
		)?;
		tx.refresh_families().save(&family).await?;
		record_issued(tx.as_mut(), family.pull_events(), request.context).await?;
		let data = &family.data().family;
		let grant = TokenGrant {
			client: &client,
			scopes: &scopes,
			resources: &resources,
			claims: &data.claims,
			origin: AccessTokenOrigin::AuthorizationCode {
				code: data.code.clone(),
				family: Some(data.id.clone()),
			},
			user: Some(UserGrant {
				authentication: &data.authentication,
				profile: &account.claims,
				nonce: None,
			}),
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
			id_token: issued.id_token,
			refresh_token: Some(next.expose().to_owned()),
		})
	}
}
