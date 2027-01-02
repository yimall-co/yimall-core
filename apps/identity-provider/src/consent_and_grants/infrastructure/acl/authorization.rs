//! `authorization`: its pending requests, the revocation of its tokens and who
//! presents one of them.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::{
	AdminError, AdministratorAuthentication, Introspection, PendingInteractions, RevocationNotices,
};
use crate::authorization::domain::{
	self as authz, AuthenticationProgress, PendingAuthorizationRequest, Prompt, TokenSubject,
};
use crate::consent_and_grants::application::ports::{
	AccessControl, AccessError, PendingRequest, PendingRequests, TokenRevocation,
};
use crate::consent_and_grants::domain::{
	ClientId, GrantKey, InvalidValue, Permissions, RequestId, RevocationCause, Subject,
};
use crate::shared_kernel::{DomainError, bearer_token};

/// The return points of `authorization` (its `interface`).
const CONSENT_RETURN_PATH: &str = "/authorize/consent/";
const RESUME_PATH: &str = "/authorize/resume/";

pub struct AuthorizationRequests(Arc<PendingInteractions>);

impl AuthorizationRequests {
	pub fn new(requests: Arc<PendingInteractions>) -> Self {
		Self(requests)
	}
}

fn translate(request: &PendingAuthorizationRequest) -> Result<PendingRequest, InvalidValue> {
	let data = request.data();
	let parameters = &data.parameters;
	let claims = &parameters.claims;
	Ok(PendingRequest {
		sub: match &data.authentication {
			AuthenticationProgress::Authenticated(user) => Some(Subject::parse(user.sub.as_str())?),
			AuthenticationProgress::Waiting | AuthenticationProgress::NoUser(_) => None,
		},
		client_id: ClientId::parse(parameters.client_id.as_str())?,
		requested: Permissions::from_names(
			parameters.scopes.iter().map(authz::Scope::as_str),
			claims
				.userinfo
				.iter()
				.chain(&claims.id_token)
				.map(|claim| claim.name.as_str()),
		)?,
		prompt_consent: parameters.prompt.contains(Prompt::Consent),
		expires_at: request.expires_at(),
	})
}

#[async_trait]
impl PendingRequests for AuthorizationRequests {
	async fn find(&self, id: &RequestId) -> Result<Option<PendingRequest>, DomainError> {
		self.0
			.open_request(id.expose())
			.await?
			.map(|request| translate(&request))
			.transpose()
			.map_err(|_| {
				DomainError::unavailable("authorization returned a request that cannot be read")
			})
	}

	fn return_location(&self, id: &RequestId) -> String {
		format!("{CONSENT_RETURN_PATH}{}", id.expose())
	}

	fn decide_again_location(&self, id: &RequestId) -> String {
		format!("{RESUME_PATH}{}", id.expose())
	}
}

/// FR-035. `authorization` revokes the same whatever the cause is (its
/// FR-136), so the cause stops here.
pub struct AuthorizationTokens(RevocationNotices);

impl AuthorizationTokens {
	pub fn new(notices: RevocationNotices) -> Self {
		Self(notices)
	}
}

#[async_trait]
impl TokenRevocation for AuthorizationTokens {
	async fn grant_revoked(&self, grant: &GrantKey, _: RevocationCause) -> Result<(), DomainError> {
		let unreadable = |_| DomainError::unavailable("authorization does not know the grant");
		let sub = authz::Subject::parse(grant.sub.as_str()).map_err(unreadable)?;
		let client_id = authz::ClientId::parse(grant.client_id.as_str()).map_err(unreadable)?;
		self.0.grant_revoked(&sub, &client_id).await.map(drop)
	}
}

/// BR-012, BR-013. The token must be directed to the issuer (decision C-03),
/// as the administration API of `authorization` asks.
pub struct AuthorizationAccess {
	introspection: Arc<Introspection>,
	administrators: AdministratorAuthentication,
}

impl AuthorizationAccess {
	pub fn new(
		introspection: Arc<Introspection>,
		administrators: AdministratorAuthentication,
	) -> Self {
		Self {
			introspection,
			administrators,
		}
	}
}

fn subject(sub: &authz::Subject) -> Result<Subject, AccessError> {
	Subject::parse(sub.as_str()).map_err(|_| AccessError::Unavailable)
}

#[async_trait]
impl AccessControl for AuthorizationAccess {
	async fn user(&self, authorization: Option<&str>) -> Result<(Subject, ClientId), AccessError> {
		let token = authorization
			.and_then(bearer_token)
			.ok_or(AccessError::Unauthenticated)?;
		// Only active with an active account.
		let active = self
			.introspection
			.internal(token)
			.await
			.map_err(|_| AccessError::Unavailable)?
			.filter(|active| active.audience.contains(&active.issuer))
			.ok_or(AccessError::Unauthenticated)?;
		match &active.subject {
			TokenSubject::User(sub) => Ok((
				subject(sub)?,
				ClientId::parse(active.client_id.as_str()).map_err(|_| AccessError::Unavailable)?,
			)),
			// `client_credentials`: there is no user behind it.
			TokenSubject::Client(_) => Err(AccessError::Unauthenticated),
		}
	}

	async fn administrator(&self, authorization: Option<&str>) -> Result<Subject, AccessError> {
		match self.administrators.authenticate(authorization).await {
			Ok(sub) => subject(&sub),
			Err(AdminError::Unauthenticated) => Err(AccessError::Unauthenticated),
			Err(AdminError::MfaRequired) => Err(AccessError::MfaRequired),
			Err(AdminError::Forbidden) => Err(AccessError::Forbidden),
			// The two in the middle never come from an authentication.
			Err(AdminError::InvalidRequest | AdminError::NotFound | AdminError::Unavailable) => {
				Err(AccessError::Unavailable)
			}
		}
	}
}
