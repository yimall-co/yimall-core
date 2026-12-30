//! The browser comes back from `authentication` or from `consent-and-grants`
//! (US-006, US-007: FR-033 to FR-045, FR-119, FR-125, FR-128, FR-129, FR-131
//! to FR-135).
//!
//! Order: the pending request, the browser (D-01), the client, the outcome of
//! `authentication` (D-02), consent and, under the advisory lock (D-13), the
//! code. Nothing is changed until the browser proved it is the one that
//! started the request.

use std::sync::Arc;

use super::ports::{
	AccountDirectory, BrowserSessions, ClientDirectory, Clock, ConsentDecision, ConsentQuery,
	ConsentResult, ConsentService, Consented, Entropy, InteractionEntry, PendingRequestQueries,
	PresentedCookies, RegisteredClient, UnitOfWork, random,
};
use super::{ClientRedirect, PageRefusal, record};
use crate::authorization::domain::{
	AuditContext, AuditEvent, AuditFact, AuthenticationGap, AuthenticationProgress,
	AuthorizationCodeValue, BrowserBinding, NoUserOutcome, PendingAuthorizationRequest,
	PendingError, PendingRequestId, Prompt, ProtocolError, RedirectUri, UserAuthentication,
};
use crate::shared_kernel::DomainError;

/// Which context sends the browser back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturningFrom {
	Authentication,
	Consent,
}

/// What the browser presents.
#[derive(Debug, Clone)]
pub struct ResumeCall {
	/// The identifier of the pending request, as received.
	pub id: String,
	/// The binding cookie set by `/authorize`.
	pub browser: Option<BrowserBinding>,
	pub cookies: PresentedCookies,
	pub from: ReturningFrom,
	pub context: AuditContext,
}

#[derive(Debug)]
pub enum ResumeOutcome {
	/// The error page.
	Refused(PageRefusal),
	/// The answer to the client: a code or an error.
	Redirect(ClientRedirect),
	/// Another screen of the flow: sign in again or consent.
	Interaction(String),
}

pub struct ResumeAuthorizationPorts {
	pub pending: Arc<dyn PendingRequestQueries>,
	pub clients: Arc<dyn ClientDirectory>,
	pub accounts: Arc<dyn AccountDirectory>,
	pub sessions: Arc<dyn BrowserSessions>,
	pub consent: Arc<dyn ConsentService>,
	pub interaction: Arc<dyn InteractionEntry>,
	pub uow: Arc<dyn UnitOfWork>,
	pub entropy: Arc<dyn Entropy>,
	pub clock: Arc<dyn Clock>,
	pub issuer: String,
}

pub struct ResumeAuthorization {
	ports: ResumeAuthorizationPorts,
}

/// The request, once its browser is known to be the one that started it.
struct Flow<'a> {
	call: &'a ResumeCall,
	id: PendingRequestId,
	request: PendingAuthorizationRequest,
}

impl ResumeAuthorization {
	pub fn new(ports: ResumeAuthorizationPorts) -> Self {
		Self { ports }
	}

	pub async fn handle(&self, call: ResumeCall) -> ResumeOutcome {
		match self.run(&call).await {
			Ok(outcome) => outcome,
			Err(refusal) => ResumeOutcome::Refused(refusal),
		}
	}

	async fn run(&self, call: &ResumeCall) -> Result<ResumeOutcome, PageRefusal> {
		let id = PendingRequestId::parse(&call.id).ok_or(PageRefusal::UnusableRequest)?;
		// FR-119, and D-02: an answered request is not found any more.
		let request = self
			.ports
			.pending
			.open_request(&id.hash(), self.ports.clock.now())
			.await
			.map_err(|_| PageRefusal::Unavailable)?
			.ok_or(PageRefusal::UnusableRequest)?;
		// D-01.
		if !call
			.browser
			.as_ref()
			.is_some_and(|browser| browser.hash().matches(&request.data().browser))
		{
			return Err(PageRefusal::OtherBrowser);
		}
		let flow = Flow { call, id, request };
		let client = match self.client(&flow).await {
			Ok(client) => client?,
			// FR-121: the URI was already validated.
			Err(_) => return Ok(self.unavailable(&flow)),
		};
		if !client.allows_grant("authorization_code") {
			return self.close(&flow, ProtocolError::UnauthorizedClient).await;
		}
		match &flow.request.data().authentication {
			AuthenticationProgress::Waiting => Err(PageRefusal::UnusableRequest),
			AuthenticationProgress::NoUser(outcome) => {
				let error = match outcome {
					NoUserOutcome::Cancelled => ProtocolError::AccessDenied,
					NoUserOutcome::LoginRequired => ProtocolError::LoginRequired,
					NoUserOutcome::AccountSelectionRequired => {
						ProtocolError::AccountSelectionRequired
					}
					NoUserOutcome::InteractionRequired => ProtocolError::InteractionRequired,
				};
				self.close(&flow, error).await
			}
			AuthenticationProgress::Authenticated(user) => self.signed_in(&flow, user).await,
		}
	}

	async fn signed_in(
		&self,
		flow: &Flow<'_>,
		user: &UserAuthentication,
	) -> Result<ResumeOutcome, PageRefusal> {
		match self.opens(flow, user).await {
			Ok(true) => {}
			// Untouched: the browser of the session can still finish.
			Ok(false) => return Err(PageRefusal::OtherBrowser),
			Err(_) => return Ok(self.unavailable(flow)),
		}
		let parameters = &flow.request.data().parameters;
		let silent = parameters.prompt.contains(Prompt::None);
		match flow
			.request
			.check_authentication(user, self.ports.clock.now())
		{
			Ok(()) => {}
			// FR-034, FR-037.
			Err(AuthenticationGap::Reauthentication) if !silent => {
				return Ok(ResumeOutcome::Interaction(
					self.ports.interaction.authentication_location(&flow.id),
				));
			}
			// FR-037, FR-039, decision D-08.
			Err(AuthenticationGap::Reauthentication | AuthenticationGap::OtherUser) => {
				return self.close(flow, ProtocolError::LoginRequired).await;
			}
			// FR-041.
			Err(AuthenticationGap::EssentialAcr) => {
				return self.close(flow, ProtocolError::AccessDenied).await;
			}
		}
		match flow.call.from {
			ReturningFrom::Authentication => {
				let query = ConsentQuery {
					sub: user.sub.clone(),
					client_id: parameters.client_id.clone(),
					scopes: parameters.scopes.clone(),
					claims: parameters.claims.clone(),
					prompt_consent: parameters.prompt.contains(Prompt::Consent),
					request_id: flow.id.clone(),
				};
				match self.ports.consent.decide(&query).await {
					Ok(ConsentDecision::Granted(consented)) => {
						self.issue(flow, user, &consented).await
					}
					// FR-038.
					Ok(ConsentDecision::Required) if silent => {
						self.close(flow, ProtocolError::ConsentRequired).await
					}
					// FR-131.
					Ok(ConsentDecision::Required) => Ok(ResumeOutcome::Interaction(
						self.ports.consent.screen_location(&flow.id),
					)),
					// FR-135.
					Ok(ConsentDecision::ClientNotActive) => Err(PageRefusal::InactiveClient),
					Err(_) => {
						self.close(flow, ProtocolError::TemporarilyUnavailable)
							.await
					}
				}
			}
			ReturningFrom::Consent => match self.ports.consent.result(&flow.id, &user.sub).await {
				Ok(ConsentResult::Accepted(consented)) => self.issue(flow, user, &consented).await,
				// FR-040.
				Ok(ConsentResult::Rejected) => self.close(flow, ProtocolError::AccessDenied).await,
				// FR-133, FR-134.
				Ok(ConsentResult::Undecided | ConsentResult::NotFound) => {
					Err(PageRefusal::NoConsentResult)
				}
				Err(_) => Ok(self.unavailable(flow)),
			},
		}
	}

	/// FR-043, FR-044. The code, its audit record and the answered request
	/// commit together.
	async fn issue(
		&self,
		flow: &Flow<'_>,
		user: &UserAuthentication,
		consented: &Consented,
	) -> Result<ResumeOutcome, PageRefusal> {
		match self.issue_locked(flow, user, consented).await {
			Ok(outcome) => outcome,
			// Nothing was saved (BR-027).
			Err(_) => Ok(self.unavailable(flow)),
		}
	}

	async fn issue_locked(
		&self,
		flow: &Flow<'_>,
		user: &UserAuthentication,
		consented: &Consented,
	) -> Result<Result<ResumeOutcome, PageRefusal>, DomainError> {
		let client_id = &flow.request.data().parameters.client_id;
		let value = AuthorizationCodeValue::from_entropy(random(self.ports.entropy.as_ref())?);
		let mut tx = self.ports.uow.begin().await?;
		tx.lock_issuance(client_id, Some(&user.sub), Some(&user.sid))
			.await?;
		let Some(mut request) = tx
			.pending_requests()
			.find_for_update(&flow.id.hash())
			.await?
		else {
			return Ok(Err(PageRefusal::UnusableRequest));
		};
		// Another outcome arrived meanwhile: it was not checked.
		if request.data().authentication != flow.request.data().authentication {
			return Ok(Err(PageRefusal::UnusableRequest));
		}
		// Checked again after the lock: a session closed before it is seen
		// here, one closed after it waits and then sees the code.
		if !self.opens(flow, user).await? {
			return Ok(Err(PageRefusal::OtherBrowser));
		}
		let now = self.ports.clock.now();
		// FR-128, FR-129. Asked once: each query is audited by its owner.
		let account = self.ports.accounts.find(&user.sub).await?;
		if !account.is_some_and(|account| account.is_active()) {
			request
				.complete(now)
				.map_err(|_| DomainError::conflict("the request was answered"))?;
			tx.pending_requests().save(&request).await?;
			tx.commit().await?;
			return Ok(Ok(self.error(flow, ProtocolError::AccessDenied)));
		}
		// Read after `now`: a suspension that happens later marks this code as
		// revoked (decision D-05).
		let client = match self.client(flow).await? {
			Ok(client) => client,
			Err(refusal) => return Ok(Err(refusal)),
		};
		let allowed = consented.scopes.intersection(&client.scopes);
		let mut code = match request.issue_code(value.hash(), &allowed, now) {
			Ok(code) => code,
			Err(PendingError::NothingGranted) => {
				drop(tx);
				return Ok(self.close(flow, ProtocolError::AccessDenied).await);
			}
			Err(_) => return Ok(Err(PageRefusal::UnusableRequest)),
		};
		code.restrict_claims(&consented.claims);
		tx.codes().insert(&code).await?;
		tx.pending_requests().save(&request).await?;
		let data = code.data();
		let event = AuditEvent::new(
			AuditFact::CodeIssued {
				client_id: data.client_id.clone(),
				sub: data.authentication.sub.clone(),
				scopes: data.scopes.clone(),
				audience: data.resources.to_strings(),
			},
			now,
			&flow.call.context,
		);
		record(tx.as_mut(), &event).await?;
		tx.commit().await?;
		let parameters = &request.data().parameters;
		Ok(Ok(ResumeOutcome::Redirect(ClientRedirect::code(
			&parameters.redirect_uri,
			parameters.state.as_ref().map(|state| state.as_str()),
			&value,
			&self.ports.issuer,
		))))
	}

	/// FR-005, FR-105: the client is read again. The outer error is a
	/// registry that did not answer.
	async fn client(
		&self,
		flow: &Flow<'_>,
	) -> Result<Result<RegisteredClient, PageRefusal>, DomainError> {
		let parameters = &flow.request.data().parameters;
		let found = self
			.ports
			.clients
			.find(parameters.client_id.as_str())
			.await?;
		Ok(match found {
			None => Err(PageRefusal::UnknownClient),
			Some(client) if !client.is_active() => Err(PageRefusal::InactiveClient),
			Some(client) => {
				let uri = parameters.redirect_uri.as_str();
				match RedirectUri::matching(uri, &client.redirect_uris) {
					Some(_) => Ok(client),
					None => Err(PageRefusal::UnregisteredRedirectUri),
				}
			}
		})
	}

	/// D-01: a slot cookie of the browser opens the session, and it is of the
	/// user that was delivered.
	async fn opens(&self, flow: &Flow<'_>, user: &UserAuthentication) -> Result<bool, DomainError> {
		let owner = self
			.ports
			.sessions
			.owner(&user.sid, &flow.call.cookies, self.ports.clock.now())
			.await?;
		Ok(owner.as_ref() == Some(&user.sub))
	}

	/// Answers the request with an error, once.
	async fn close(
		&self,
		flow: &Flow<'_>,
		error: ProtocolError,
	) -> Result<ResumeOutcome, PageRefusal> {
		match self.complete(&flow.id).await {
			Ok(true) => Ok(self.error(flow, error)),
			Ok(false) => Err(PageRefusal::UnusableRequest),
			Err(_) => Ok(self.unavailable(flow)),
		}
	}

	async fn complete(&self, id: &PendingRequestId) -> Result<bool, DomainError> {
		let now = self.ports.clock.now();
		let mut tx = self.ports.uow.begin().await?;
		let Some(mut request) = tx.pending_requests().find_for_update(&id.hash()).await? else {
			return Ok(false);
		};
		if request.complete(now).is_err() {
			return Ok(false);
		}
		tx.pending_requests().save(&request).await?;
		tx.commit().await?;
		Ok(true)
	}

	fn error(&self, flow: &Flow<'_>, error: ProtocolError) -> ResumeOutcome {
		let parameters = &flow.request.data().parameters;
		ResumeOutcome::Redirect(ClientRedirect::error(
			&parameters.redirect_uri,
			parameters.state.as_ref().map(|state| state.as_str()),
			error,
			&self.ports.issuer,
		))
	}

	fn unavailable(&self, flow: &Flow<'_>) -> ResumeOutcome {
		self.error(flow, ProtocolError::TemporarilyUnavailable)
	}
}
