//! Introspection (US-015, RFC 7662): the service the contexts of the Identity
//! Provider call in process (FR-137) and the endpoint of the resource servers
//! (FR-094 to FR-097).

use std::sync::Arc;

use super::ports::{AccountDirectory, AuthMethod};
use super::{
	AccessTokenInspector, ClientAuthError, ClientAuthenticator, ClientCall, PresentedCredentials,
};
use crate::authorization::domain::{
	Acr, Audience, ClientId, Jti, ProtocolError, ResourceCatalog, ScopeSet, TokenSubject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// An active access token (FR-096).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveToken {
	pub issuer: String,
	pub jti: Jti,
	pub client_id: ClientId,
	pub subject: TokenSubject,
	pub scopes: ScopeSet,
	pub audience: Vec<String>,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	/// `None` with `client_credentials`.
	pub acr: Option<Acr>,
	/// `None` with `client_credentials`.
	pub auth_time: Option<Timestamp>,
}

pub struct IntrospectionPorts {
	pub inspector: Arc<AccessTokenInspector>,
	pub accounts: Arc<dyn AccountDirectory>,
}

pub struct Introspection {
	ports: IntrospectionPorts,
}

impl Introspection {
	pub fn new(ports: IntrospectionPorts) -> Self {
		Self { ports }
	}

	/// For the other contexts of the Identity Provider: the `aud` of the token
	/// is not looked at. `None`: not active. An error means nothing is known
	/// about the token.
	pub async fn internal(&self, token: &str) -> Result<Option<ActiveToken>, DomainError> {
		self.active(token, |_| true).await
	}

	/// `audience` decides before the account is asked: each query of it is
	/// audited by its owner.
	async fn active(
		&self,
		token: &str,
		audience: impl Fn(&Audience) -> bool + Send,
	) -> Result<Option<ActiveToken>, DomainError> {
		let Some((record, _)) = self.ports.inspector.live(token).await? else {
			return Ok(None);
		};
		let record = record.data();
		let data = &record.token;
		if !audience(&data.audience) {
			return Ok(None);
		}
		if let Some(sub) = data.subject.user() {
			let account = self.ports.accounts.find(sub).await?;
			if !account.is_some_and(|account| account.is_active()) {
				return Ok(None);
			}
		}
		let authentication = data.authentication.as_ref();
		Ok(Some(ActiveToken {
			issuer: self.ports.inspector.issuer().to_owned(),
			jti: data.jti.clone(),
			client_id: data.client_id.clone(),
			subject: data.subject.clone(),
			scopes: data.scopes.clone(),
			audience: data.audience.values().to_vec(),
			issued_at: record.issued_at,
			expires_at: record.expires_at,
			acr: authentication.map(|a| a.acr),
			auth_time: authentication.map(|a| a.auth_time),
		}))
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntrospectionOutcome {
	Active(Box<ActiveToken>),
	Inactive,
	/// 403 `unauthorized_client` (FR-095).
	NotAllowed,
	Refused(ProtocolError),
	InvalidClient {
		via_header: bool,
	},
	Unavailable,
}

pub struct IntrospectionEndpointPorts {
	pub authenticator: Arc<ClientAuthenticator>,
	pub introspection: Arc<Introspection>,
	pub resources: ResourceCatalog,
}

pub struct IntrospectionEndpoint {
	ports: IntrospectionEndpointPorts,
}

impl IntrospectionEndpoint {
	pub fn new(ports: IntrospectionEndpointPorts) -> Self {
		Self { ports }
	}

	/// In order: the format, the caller, its right to ask, the token. The
	/// contexts of the Identity Provider do not come through here: they call
	/// [`Introspection::internal`] in process.
	pub async fn handle(&self, call: ClientCall) -> IntrospectionOutcome {
		self.process(call).await.unwrap_or_else(|_| {
			eprintln!("identity-provider: authorization: introspection endpoint unavailable");
			IntrospectionOutcome::Unavailable
		})
	}

	async fn process(&self, call: ClientCall) -> Result<IntrospectionOutcome, DomainError> {
		let refused = Ok(IntrospectionOutcome::Refused(ProtocolError::InvalidRequest));
		if !call.well_formed || call.form.has_repetitions() || call.form.has_unreadable_text() {
			return refused;
		}
		let presented = PresentedCredentials::read(&call.authorization, &call.form);
		let authenticated = self
			.ports
			.authenticator
			.authenticate(&presented, &call.context(), None)
			.await;
		let caller = match authenticated {
			Ok(client) => client,
			Err(ClientAuthError::Invalid { via_header }) => {
				return Ok(IntrospectionOutcome::InvalidClient { via_header });
			}
			Err(ClientAuthError::Unavailable(error)) => return Err(error),
		};
		// A public client proves nothing: anyone could claim to be it.
		if caller.auth_method == AuthMethod::None
			|| !self.ports.resources.is_resource_server(&caller.client_id)
		{
			return Ok(IntrospectionOutcome::NotAllowed);
		}
		let Some(token) = call.form.get("token") else {
			return refused;
		};
		let own = self.ports.resources.uris_of(&caller.client_id);
		let found = self
			.ports
			.introspection
			.active(token, |audience| {
				own.iter().any(|uri| audience.contains(uri.as_str()))
			})
			.await?;
		Ok(found.map_or(IntrospectionOutcome::Inactive, |token| {
			IntrospectionOutcome::Active(Box::new(token))
		}))
	}
}
