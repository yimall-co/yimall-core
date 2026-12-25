//! The `authorization_code` grant (US-009).

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{
	AccountDirectory, ClientDirectory, Clock, CodeQueries, Entropy, RegisteredClient, Transaction,
	UnitOfWork, random,
};
use super::{
	GrantError, GrantHandler, GrantRequest, RequestForm, TokenGrant, TokenIssuer, TokenResponse,
	UserGrant, record, record_issued, revoke_scope,
};
use crate::authorization::domain::{
	AccessTokenOrigin, AuditEvent, AuditFact, AuthorizationCode, AuthorizationCodeValue,
	CodeVerifier, FamilyId, NewRefreshFamily, ProtocolError, RedemptionError, RefreshFamily,
	RefreshTokenValue, RejectionReason, RevocationCause, RevocationScope, Scope,
};
use crate::shared_kernel::{DomainError, Timestamp};

pub struct CodeExchangePorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub accounts: Arc<dyn AccountDirectory>,
	pub codes: Arc<dyn CodeQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
	pub entropy: Arc<dyn Entropy>,
	pub issuer: Arc<TokenIssuer>,
}

/// What the form of the grant carries (FR-055 to FR-057).
struct Exchange<'a> {
	code: &'a str,
	redirect_uri: &'a str,
	verifier: CodeVerifier,
}

impl<'a> Exchange<'a> {
	fn read(form: &'a RequestForm) -> Result<Self, ProtocolError> {
		let required = |name| form.get(name).ok_or(ProtocolError::InvalidRequest);
		Ok(Self {
			code: required("code")?,
			verifier: CodeVerifier::parse(required("code_verifier")?)?,
			// A missing one is not identical to the authorized one (FR-056).
			redirect_uri: form.get("redirect_uri").unwrap_or_default(),
		})
	}
}

pub struct CodeExchange {
	ports: CodeExchangePorts,
}

#[async_trait]
impl GrantHandler for CodeExchange {
	/// One transaction: the code, the tokens, the audit trail and the outbox
	/// commit together or not at all. The refusals that leave a trace (reuse,
	/// PKCE) commit it before answering the error.
	async fn handle(&self, request: GrantRequest<'_>) -> Result<TokenResponse, GrantError> {
		let exchange = Exchange::read(request.form)?;
		let invalid = GrantError::Refused(ProtocolError::InvalidGrant);
		let Some(value) = AuthorizationCodeValue::parse(exchange.code) else {
			return Err(invalid);
		};
		let hash = value.hash();
		let Some(owner) = self.ports.codes.code_owner(&hash).await? else {
			return Err(invalid);
		};
		let mut tx = self.ports.uow.begin().await?;
		// Before any row lock (decision D-13).
		tx.lock_issuance(&owner.client_id, Some(&owner.sub), Some(&owner.sid))
			.await?;
		let Some(mut code) = tx.codes().find_for_update(&hash).await? else {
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
		if let Err(error) = code.redeem(
			&presenter.client_id,
			exchange.redirect_uri,
			&exchange.verifier,
			presenter.tokens_invalid_before,
			now,
		) {
			self.refuse(tx, &code, error, &request, now).await?;
			return Err(invalid);
		}
		let Some(client) = client else {
			return Err(invalid);
		};
		// FR-128, FR-129. Asked once: each query is audited by its owner.
		let account = self.ports.accounts.find(&owner.sub).await?;
		let Some(account) = account.filter(|account| account.is_active()) else {
			return Err(invalid);
		};
		let data = code.data();
		let resources = data.resources.narrow(
			&request
				.form
				.all("resource")
				.into_iter()
				.map(str::to_owned)
				.collect::<Vec<_>>(),
		)?;
		tx.codes().save(&code).await?;
		// BR-007.
		let refresh = (client.allows_grant("refresh_token")
			&& data.scopes.contains(Scope::OFFLINE_ACCESS))
		.then(|| self.start_family(&code, &client, now))
		.transpose()?;
		let mut family_id = None;
		let mut refresh_token = None;
		if let Some((mut family, value)) = refresh {
			tx.refresh_families().insert(&family).await?;
			record_issued(tx.as_mut(), family.pull_events(), request.context).await?;
			family_id = Some(family.data().family.id.clone());
			refresh_token = Some(value.expose().to_owned());
		}
		let grant = TokenGrant {
			client: &client,
			scopes: &data.scopes,
			resources: &resources,
			claims: &data.claims,
			origin: AccessTokenOrigin::AuthorizationCode {
				code: hash,
				family: family_id,
			},
			user: Some(UserGrant {
				authentication: &data.authentication,
				profile: &account.claims,
				nonce: data.nonce.as_ref(),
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
			scope: data.scopes.to_string(),
			id_token: issued.id_token,
			refresh_token,
		})
	}
}

impl CodeExchange {
	pub fn new(ports: CodeExchangePorts) -> Self {
		Self { ports }
	}

	/// Commits what a refusal leaves behind: a reused code revokes everything
	/// issued with it (FR-059, decision D-10); a PKCE failure is only audited.
	async fn refuse(
		&self,
		mut tx: Box<dyn Transaction + '_>,
		code: &AuthorizationCode,
		error: RedemptionError,
		request: &GrantRequest<'_>,
		now: Timestamp,
	) -> Result<(), DomainError> {
		let reason = match error {
			RedemptionError::Reused => {
				revoke_scope(
					tx.as_mut(),
					&RevocationScope::Code(code.data().hash.clone()),
					RevocationCause::CodeReuse,
					now,
					request.context,
				)
				.await?;
				RejectionReason::CodeReuse
			}
			RedemptionError::PkceMismatch => RejectionReason::PkceFailed,
			_ => return Ok(()),
		};
		record(tx.as_mut(), &rejection(reason, request, now)).await?;
		tx.commit().await
	}

	/// A family with its first token (FR-062, BR-006).
	fn start_family(
		&self,
		code: &AuthorizationCode,
		client: &RegisteredClient,
		now: Timestamp,
	) -> Result<(RefreshFamily, RefreshTokenValue), DomainError> {
		let entropy = self.ports.entropy.as_ref();
		let value = RefreshTokenValue::from_entropy(random(entropy)?);
		let id = FamilyId::from_entropy(random(entropy)?);
		let data = code.data();
		let family = RefreshFamily::start(
			NewRefreshFamily {
				id,
				client_id: client.client_id.clone(),
				scopes: data.scopes.clone(),
				// What was authorized, not what this request narrowed.
				resources: data.resources.clone(),
				claims: data.claims.clone(),
				authentication: data.authentication.clone(),
				code: data.hash.clone(),
				token: value.hash(),
			},
			now,
		);
		Ok((family, value))
	}
}

pub(super) fn rejection(
	reason: RejectionReason,
	request: &GrantRequest<'_>,
	now: Timestamp,
) -> AuditEvent {
	let fact = AuditFact::Rejected {
		reason,
		client_id: Some(request.client.client_id.as_str().to_owned()),
	};
	AuditEvent::new(fact, now, request.context)
}
