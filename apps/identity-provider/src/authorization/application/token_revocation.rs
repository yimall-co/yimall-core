//! Revocation endpoint (US-014, RFC 7009, FR-088 to FR-093).

use std::sync::Arc;

use super::ports::{Clock, RegisteredClient, TokenQueries, UnitOfWork};
use super::{
	AccessTokenInspector, ClientAuthError, ClientAuthenticator, ClientCall, PresentedCredentials,
	revoke_access_token, revoke_scope,
};
use crate::authorization::domain::{
	AuditContext, ProtocolError, RefreshTokenValue, RevocationCause, RevocationScope,
};
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevocationOutcome {
	/// 200: revoked, or there was nothing to revoke.
	Done,
	Refused(ProtocolError),
	InvalidClient {
		via_header: bool,
	},
	Unavailable,
}

pub struct TokenRevocationPorts {
	pub authenticator: Arc<ClientAuthenticator>,
	pub inspector: Arc<AccessTokenInspector>,
	pub tokens: Arc<dyn TokenQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
}

pub struct TokenRevocation {
	ports: TokenRevocationPorts,
}

impl TokenRevocation {
	pub fn new(ports: TokenRevocationPorts) -> Self {
		Self { ports }
	}

	/// In order: the format, the client, the token.
	pub async fn handle(&self, call: ClientCall) -> RevocationOutcome {
		self.process(call).await.unwrap_or_else(|_| {
			// Without the detail: it could carry data of a dependency.
			eprintln!("identity-provider: authorization: revocation endpoint unavailable");
			RevocationOutcome::Unavailable
		})
	}

	async fn process(&self, call: ClientCall) -> Result<RevocationOutcome, DomainError> {
		let refused = Ok(RevocationOutcome::Refused(ProtocolError::InvalidRequest));
		if !call.well_formed || call.form.has_repetitions() || call.form.has_unreadable_text() {
			return refused;
		}
		let context = call.context();
		let presented = PresentedCredentials::read(&call.authorization, &call.form);
		let authenticated = self
			.ports
			.authenticator
			.authenticate(&presented, &context, None)
			.await;
		let client = match authenticated {
			Ok(client) => client,
			Err(ClientAuthError::Invalid { via_header }) => {
				return Ok(RevocationOutcome::InvalidClient { via_header });
			}
			Err(ClientAuthError::Unavailable(error)) => return Err(error),
		};
		let Some(token) = call.form.get("token") else {
			return refused;
		};
		// FR-093: the hint only says where to look first.
		if call.form.get("token_type_hint") == Some("access_token") {
			if let Some(outcome) = self.access(token, &client, &context).await? {
				return Ok(outcome);
			}
			if let Some(outcome) = self.refresh(token, &client, &context).await? {
				return Ok(outcome);
			}
		} else {
			if let Some(outcome) = self.refresh(token, &client, &context).await? {
				return Ok(outcome);
			}
			if let Some(outcome) = self.access(token, &client, &context).await? {
				return Ok(outcome);
			}
		}
		// FR-091: unknown.
		Ok(RevocationOutcome::Done)
	}

	/// `None`: not a refresh token. A rotated one names its family too.
	async fn refresh(
		&self,
		token: &str,
		client: &RegisteredClient,
		context: &AuditContext,
	) -> Result<Option<RevocationOutcome>, DomainError> {
		let Some(value) = RefreshTokenValue::parse(token) else {
			return Ok(None);
		};
		let Some(family) = self.ports.tokens.family_of_token(&value.hash()).await? else {
			return Ok(None);
		};
		let now = self.ports.clock.now();
		let data = &family.data().family;
		if data.client_id != client.client_id {
			return Ok(Some(foreign(family.is_active(now, None))));
		}
		// What a suspension already revoked stays as it is (D-05, FR-091).
		let marked = client
			.tokens_invalid_before
			.is_some_and(|mark| !family.data().created_at.is_after(mark));
		if !marked {
			let mut tx = self.ports.uow.begin().await?;
			revoke_scope(
				tx.as_mut(),
				&RevocationScope::Family(data.id.clone()),
				RevocationCause::ClientRequest,
				now,
				context,
			)
			.await?;
			tx.commit().await?;
		}
		Ok(Some(RevocationOutcome::Done))
	}

	/// `None`: not an access token.
	async fn access(
		&self,
		token: &str,
		client: &RegisteredClient,
		context: &AuditContext,
	) -> Result<Option<RevocationOutcome>, DomainError> {
		let Some(record) = self.ports.inspector.find(token).await? else {
			return Ok(None);
		};
		let now = self.ports.clock.now();
		let data = &record.data().token;
		if data.client_id != client.client_id {
			return Ok(Some(foreign(record.is_active(now, None))));
		}
		if record.is_active(now, client.tokens_invalid_before) {
			let mut tx = self.ports.uow.begin().await?;
			revoke_access_token(
				tx.as_mut(),
				&data.jti,
				RevocationCause::ClientRequest,
				now,
				context,
			)
			.await?;
			tx.commit().await?;
		}
		Ok(Some(RevocationOutcome::Done))
	}
}

/// FR-092: a live token of another client is refused and stays; a dead one is
/// answered as any other dead token (FR-091).
fn foreign(active: bool) -> RevocationOutcome {
	if active {
		RevocationOutcome::Refused(ProtocolError::InvalidRequest)
	} else {
		RevocationOutcome::Done
	}
}
