//! Anti-corruption layer over `authorization`: who presents an access token to
//! the streams API (FR-037, FR-083) and which clients hold active tokens of a
//! user (BR-015). In process, by typed identifiers; no schema is crossed.
//!
//! The membership half of `consent-and-grants` does not exist yet: only the
//! clients with active tokens are answered.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{
	ClientAuthError, ClientAuthenticator, ClientIdentity, ClientMembershipQuery, MembershipError,
};
use crate::audit_and_security::domain::{ClientId, Subject};
use crate::authorization::application::{ActiveToken, ClientMembership, Introspection};
use crate::authorization::domain::{self as authz, TokenSubject};
use crate::shared_kernel::{DomainError, bearer_token};

/// Deadline of each query to `authorization` (FR-083, BR-025).
pub const AUTHORIZATION_TIMEOUT: Duration = Duration::from_secs(2);

/// The scope that manages a stream (BR-020).
const SSF_MANAGE: &str = "ssf.manage";

/// The introspection `authorization` offers to internal contexts (FR-137).
#[async_trait]
pub trait TokenIntrospection: Send + Sync {
	/// `None`: not active. An error: nothing is known about the token.
	async fn introspect(&self, token: &str) -> Result<Option<ActiveToken>, DomainError>;
}

#[async_trait]
impl TokenIntrospection for Introspection {
	async fn introspect(&self, token: &str) -> Result<Option<ActiveToken>, DomainError> {
		self.internal(token).await
	}
}

/// FR-037: an active access token obtained with `client_credentials` and the
/// scope `ssf.manage`.
pub struct IntrospectionClientAuthenticator {
	introspection: Arc<dyn TokenIntrospection>,
	timeout: Duration,
}

impl IntrospectionClientAuthenticator {
	pub fn new(introspection: Arc<dyn TokenIntrospection>) -> Self {
		Self {
			introspection,
			timeout: AUTHORIZATION_TIMEOUT,
		}
	}

	/// Another deadline (tests).
	pub fn with_timeout(mut self, timeout: Duration) -> Self {
		self.timeout = timeout;
		self
	}
}

#[async_trait]
impl ClientAuthenticator for IntrospectionClientAuthenticator {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<ClientIdentity, ClientAuthError> {
		let token = authorization
			.and_then(bearer_token)
			.ok_or(ClientAuthError::Unauthenticated)?;
		let active = tokio::time::timeout(self.timeout, self.introspection.introspect(token))
			.await
			.map_err(|_| ClientAuthError::Unavailable)?
			.map_err(|_| ClientAuthError::Unavailable)?
			.ok_or(ClientAuthError::Unauthenticated)?;
		// A token of a user is not one of `client_credentials`.
		if !matches!(active.subject, TokenSubject::Client(_)) {
			return Err(ClientAuthError::Unauthenticated);
		}
		if !active.scopes.contains(SSF_MANAGE) {
			return Err(ClientAuthError::Forbidden);
		}
		ClientId::parse(active.client_id.as_str())
			.map(ClientIdentity::new)
			.map_err(|_| ClientAuthError::Unauthenticated)
	}
}

/// BR-015: the clients with active tokens of a user (FR-141 of
/// `authorization`).
pub struct AuthorizationClientMembership {
	membership: ClientMembership,
}

impl AuthorizationClientMembership {
	pub fn new(membership: ClientMembership) -> Self {
		Self { membership }
	}
}

#[async_trait]
impl ClientMembershipQuery for AuthorizationClientMembership {
	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, MembershipError> {
		// An account `authorization` could never have issued tokens for.
		let Ok(sub) = authz::Subject::parse(sub.as_str()) else {
			return Ok(Vec::new());
		};
		let clients = tokio::time::timeout(AUTHORIZATION_TIMEOUT, self.membership.clients_of(&sub))
			.await
			.map_err(|_| MembershipError)?
			.map_err(|_| MembershipError)?;
		clients
			.iter()
			.map(|client| ClientId::parse(client.as_str()).map_err(|_| MembershipError))
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authorization::domain::{Jti, ScopeSet};
	use crate::shared_kernel::Timestamp;

	/// Answers late or not at all.
	struct Broken {
		delay: Duration,
	}

	#[async_trait]
	impl TokenIntrospection for Broken {
		async fn introspect(&self, _: &str) -> Result<Option<ActiveToken>, DomainError> {
			tokio::time::sleep(self.delay).await;
			Err(DomainError::unavailable("down"))
		}
	}

	struct Fixed(Option<ActiveToken>);

	#[async_trait]
	impl TokenIntrospection for Fixed {
		async fn introspect(&self, _: &str) -> Result<Option<ActiveToken>, DomainError> {
			Ok(self.0.clone())
		}
	}

	fn active(subject: TokenSubject, scopes: &str) -> ActiveToken {
		let at = Timestamp::from_epoch_secs(1);
		ActiveToken {
			issuer: "https://idp.yimall.co".to_owned(),
			jti: Jti::parse("j-1").unwrap(),
			client_id: authz::ClientId::parse("app-a").unwrap(),
			subject,
			scopes: ScopeSet::parse(scopes).unwrap(),
			audience: Vec::new(),
			issued_at: at,
			expires_at: at,
			acr: None,
			auth_time: None,
		}
	}

	// FR-037: inactive or of a user is 401; without `ssf.manage` is 403
	#[tokio::test]
	async fn only_a_client_token_with_ssf_manage_is_admitted() {
		let client = || TokenSubject::Client(authz::ClientId::parse("app-a").unwrap());
		let user = TokenSubject::User(
			authz::Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
		);
		for (token, expected) in [
			(None, Err(ClientAuthError::Unauthenticated)),
			(
				Some(active(user, "ssf.manage")),
				Err(ClientAuthError::Unauthenticated),
			),
			(
				Some(active(client(), "profile")),
				Err(ClientAuthError::Forbidden),
			),
			(
				Some(active(client(), "ssf.manage")),
				Ok(ClientIdentity::new(ClientId::parse("app-a").unwrap())),
			),
		] {
			let acl = IntrospectionClientAuthenticator::new(Arc::new(Fixed(token)));
			assert_eq!(acl.authenticate(Some("Bearer t")).await, expected);
		}
	}

	// FR-083: fails closed with 503, never as if the token were unknown
	#[tokio::test]
	async fn a_failing_or_slow_introspection_is_unavailable() {
		for delay in [Duration::ZERO, Duration::from_secs(5)] {
			let acl = IntrospectionClientAuthenticator::new(Arc::new(Broken { delay }))
				.with_timeout(Duration::from_millis(20));
			assert_eq!(
				acl.authenticate(Some("Bearer t")).await,
				Err(ClientAuthError::Unavailable)
			);
			assert_eq!(
				acl.authenticate(None).await,
				Err(ClientAuthError::Unauthenticated)
			);
		}
	}
}
