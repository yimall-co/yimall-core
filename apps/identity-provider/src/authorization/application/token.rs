//! The token endpoint (US-008, US-019): what happens before any grant, and the
//! seam where each grant is processed.

use std::collections::HashMap;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use async_trait::async_trait;

use super::audit_trail::count_failure;
use super::ports::{Clock, RegisteredClient, TokenAttemptQueries, UnitOfWork};
use super::{
	ClientAuthError, ClientAuthenticator, PresentedCredentials, RequestForm, record_rejection,
};
use crate::authorization::domain::{AttemptKey, AuditContext, ProtocolError, RejectionReason};
use crate::shared_kernel::DomainError;

/// The grant types (BR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantType {
	AuthorizationCode,
	RefreshToken,
	ClientCredentials,
}

impl GrantType {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::AuthorizationCode => "authorization_code",
			Self::RefreshToken => "refresh_token",
			Self::ClientCredentials => "client_credentials",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		[
			Self::AuthorizationCode,
			Self::RefreshToken,
			Self::ClientCredentials,
		]
		.into_iter()
		.find(|grant| grant.as_str() == raw)
	}
}

/// A request whose client is authenticated, active and registered for the
/// grant.
#[derive(Debug)]
pub struct GrantRequest<'a> {
	pub client: &'a RegisteredClient,
	pub form: &'a RequestForm,
	pub context: &'a AuditContext,
}

/// The successful answer (FR-060). `Debug` is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenResponse {
	pub access_token: String,
	pub expires_in: i64,
	pub scope: String,
	pub id_token: Option<String>,
	pub refresh_token: Option<String>,
}

impl fmt::Debug for TokenResponse {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("TokenResponse(<redacted>)")
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantError {
	/// A protocol error. `invalid_grant` counts for the limit of the pair.
	Refused(ProtocolError),
	/// Answered with 503 (FR-120).
	Unavailable(DomainError),
}

impl From<ProtocolError> for GrantError {
	fn from(error: ProtocolError) -> Self {
		Self::Refused(error)
	}
}

impl From<DomainError> for GrantError {
	fn from(error: DomainError) -> Self {
		Self::Unavailable(error)
	}
}

/// One grant. The handler opens its own transactions (taking
/// `lock_issuance` before any row lock) and records its own audit events,
/// including the rejections of code reuse, refresh reuse and PKCE, in the
/// transaction of what they revoke. The endpoint only counts the failure.
#[async_trait]
pub trait GrantHandler: Send + Sync {
	async fn handle(&self, request: GrantRequest<'_>) -> Result<TokenResponse, GrantError>;
}

/// The grants the server processes. A grant without handler is answered
/// `unsupported_grant_type`.
#[derive(Clone, Default)]
pub struct GrantHandlers(HashMap<GrantType, Arc<dyn GrantHandler>>);

impl GrantHandlers {
	pub fn new() -> Self {
		Self::default()
	}

	pub fn with(mut self, grant: GrantType, handler: Arc<dyn GrantHandler>) -> Self {
		self.0.insert(grant, handler);
		self
	}
}

/// What the edge read from the request.
#[derive(Debug)]
pub struct TokenCall {
	/// `false` if it is not a POST with a readable urlencoded body (FR-046).
	pub well_formed: bool,
	pub form: RequestForm,
	/// The values of every `Authorization` header. Never log them.
	pub authorization: Vec<String>,
	/// Address of the socket.
	pub ip: Option<IpAddr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenOutcome {
	Issued(TokenResponse),
	Refused(ProtocolError),
	/// `invalid_client`; `via_header` selects 401 over 400 (FR-052).
	InvalidClient {
		via_header: bool,
	},
	/// The pair is blocked (FR-109).
	RateLimited {
		retry_after_secs: i64,
	},
	Unavailable,
}

pub struct TokenEndpointPorts {
	pub authenticator: Arc<ClientAuthenticator>,
	pub attempts: Arc<dyn TokenAttemptQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
	pub grants: GrantHandlers,
}

pub struct TokenEndpoint {
	ports: TokenEndpointPorts,
}

impl TokenEndpoint {
	pub fn new(ports: TokenEndpointPorts) -> Self {
		Self { ports }
	}

	/// In order: the block of the pair, the format, the client, the grant.
	pub async fn handle(&self, call: TokenCall) -> TokenOutcome {
		self.process(call).await.unwrap_or_else(|_| {
			// Without the detail: it could carry data of a dependency.
			eprintln!("identity-provider: authorization: token endpoint unavailable");
			TokenOutcome::Unavailable
		})
	}

	async fn process(&self, call: TokenCall) -> Result<TokenOutcome, DomainError> {
		let presented = PresentedCredentials::read(&call.authorization, &call.form);
		// Without a socket address every caller shares one pair.
		let ip = call.ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
		let key = AttemptKey::new(presented.client_id().unwrap_or_default(), ip);
		let context = AuditContext {
			ip: call.ip,
			correlation_id: None,
		};
		let now = self.ports.clock.now();
		if let Some(retry_after_secs) = self.ports.attempts.retry_after(&key, now).await? {
			record_rejection(
				self.ports.uow.as_ref(),
				RejectionReason::RateLimited,
				presented.client_id(),
				now,
				&context,
				None,
			)
			.await?;
			return Ok(TokenOutcome::RateLimited { retry_after_secs });
		}
		let refused = |error| Ok(TokenOutcome::Refused(error));
		if !call.well_formed || call.form.has_repetitions() || call.form.has_unreadable_text() {
			return refused(ProtocolError::InvalidRequest);
		}
		let client = match self
			.ports
			.authenticator
			.authenticate(&presented, &context, Some(&key))
			.await
		{
			Ok(client) => client,
			Err(ClientAuthError::Invalid { via_header }) => {
				return Ok(TokenOutcome::InvalidClient { via_header });
			}
			Err(ClientAuthError::Unavailable(error)) => return Err(error),
		};
		let Some(grant_type) = call.form.get("grant_type") else {
			return refused(ProtocolError::InvalidRequest);
		};
		let Some(grant) = GrantType::parse(grant_type) else {
			return refused(ProtocolError::UnsupportedGrantType);
		};
		if !client.allows_grant(grant.as_str()) {
			return refused(ProtocolError::UnauthorizedClient);
		}
		let Some(handler) = self.ports.grants.0.get(&grant) else {
			return refused(ProtocolError::UnsupportedGrantType);
		};
		let request = GrantRequest {
			client: &client,
			form: &call.form,
			context: &context,
		};
		match handler.handle(request).await {
			Ok(response) => Ok(TokenOutcome::Issued(response)),
			Err(GrantError::Unavailable(error)) => Err(error),
			Err(GrantError::Refused(error)) => {
				if matches!(
					error,
					ProtocolError::InvalidGrant | ProtocolError::InvalidClient
				) {
					// Read again: the grant may have taken a while.
					let now = self.ports.clock.now();
					count_failure(self.ports.uow.as_ref(), &key, now).await?;
				}
				refused(error)
			}
		}
	}
}
