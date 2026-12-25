//! Real adapter of the contract with `authorization` (BR-019; FR-001 to
//! FR-005, FR-052, FR-053): an anti-corruption layer over the in-process use
//! cases of that context. Its types stop here and no schema is crossed.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authentication::application::ports::{
	AuthenticationOutcome, AuthorizationResultSink, NoUserResult, PendingAuthorizationRequest,
	PendingRequest, PendingRequestId, PendingRequestUnavailable, Prompt, PromptSet,
	RequestedLogout, ResultSinkError,
};
use crate::authentication::domain::{Acr, CloseCause, SessionId, Subject};
use crate::authorization::application::PendingInteractions;
use crate::authorization::application::ports::SessionEnded;
use crate::authorization::domain::{self as authz, RevocationCause};

/// The return point of `authorization` (its `interface`).
const RESUME_PATH: &str = "/authorize/resume/";
const LOGOUT_RETURN_PATH: &str = "/logout/resume/";

pub struct AuthorizationAcl {
	requests: Arc<PendingInteractions>,
	sessions: Arc<dyn SessionEnded>,
}

impl AuthorizationAcl {
	/// `sessions` revokes the tokens of an ended session: a notice is only
	/// confirmed once it did.
	pub fn new(requests: Arc<PendingInteractions>, sessions: Arc<dyn SessionEnded>) -> Self {
		Self { requests, sessions }
	}
}

fn prompt(value: authz::Prompt) -> Prompt {
	match value {
		authz::Prompt::None => Prompt::None,
		authz::Prompt::Login => Prompt::Login,
		authz::Prompt::Consent => Prompt::Consent,
		authz::Prompt::SelectAccount => Prompt::SelectAccount,
		authz::Prompt::Create => Prompt::Create,
	}
}

fn acr(value: authz::Acr) -> Acr {
	match value {
		authz::Acr::Pwd => Acr::Pwd,
		authz::Acr::Mfa => Acr::Mfa,
	}
}

#[async_trait]
impl PendingAuthorizationRequest for AuthorizationAcl {
	async fn find(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<PendingRequest>, PendingRequestUnavailable> {
		let found = self
			.requests
			.find(id.as_str())
			.await
			.map_err(|_| PendingRequestUnavailable)?;
		let Some(parameters) = found else {
			return Ok(None);
		};
		let id_token_hint_sub = parameters
			.id_token_hint_sub
			.as_ref()
			.map(|sub| Subject::restore(sub.as_str()))
			.transpose()
			.map_err(|_| PendingRequestUnavailable)?;
		Ok(Some(PendingRequest {
			id: id.clone(),
			prompt: PromptSet::new(parameters.prompt.iter().map(prompt)),
			max_age: parameters.max_age.map(|max| max.secs()),
			acr_values: parameters.acr_values.iter().copied().map(acr).collect(),
			login_hint: parameters.login_hint,
			id_token_hint_sub,
			client_id: Some(parameters.client_id.as_str().to_owned()),
		}))
	}

	async fn find_logout(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<RequestedLogout>, PendingRequestUnavailable> {
		let found = self
			.requests
			.find_logout(id.as_str())
			.await
			.map_err(|_| PendingRequestUnavailable)?;
		found
			.map(|(sub, logout_hint)| {
				let sub = sub
					.map(|sub| Subject::restore(sub.as_str()))
					.transpose()
					.map_err(|_| PendingRequestUnavailable)?;
				Ok(RequestedLogout { sub, logout_hint })
			})
			.transpose()
	}
}

#[async_trait]
impl AuthorizationResultSink for AuthorizationAcl {
	async fn deliver(
		&self,
		id: &PendingRequestId,
		outcome: AuthenticationOutcome,
	) -> Result<(), ResultSinkError> {
		let recorded = match outcome {
			AuthenticationOutcome::Authenticated(result) => {
				let invalid = |_| ResultSinkError::Unavailable;
				let authentication = authz::UserAuthentication {
					sub: authz::Subject::parse(result.sub.as_str()).map_err(invalid)?,
					auth_time: result.auth_time,
					acr: match result.acr {
						Acr::Pwd => authz::Acr::Pwd,
						Acr::Mfa => authz::Acr::Mfa,
					},
					// BR-005: the `amr` derives from the `acr`.
					amr: authz::Amr::new(
						result
							.acr
							.amr_values()
							.into_iter()
							.map(str::to_owned)
							.collect(),
					)
					.map_err(invalid)?,
					sid: authz::SessionId::parse(result.sid.as_str()).map_err(invalid)?,
				};
				self.requests
					.authenticated(id.as_str(), authentication)
					.await
			}
			AuthenticationOutcome::NoUser(result) => {
				let outcome = match result {
					NoUserResult::Cancelled => authz::NoUserOutcome::Cancelled,
					NoUserResult::LoginRequired => authz::NoUserOutcome::LoginRequired,
					NoUserResult::AccountSelectionRequired => {
						authz::NoUserOutcome::AccountSelectionRequired
					}
					NoUserResult::InteractionRequired => authz::NoUserOutcome::InteractionRequired,
				};
				self.requests.without_user(id.as_str(), outcome).await
			}
		};
		match recorded {
			Ok(true) => Ok(()),
			Ok(false) => Err(ResultSinkError::RequestGone),
			Err(_) => Err(ResultSinkError::Unavailable),
		}
	}

	async fn session_closed(
		&self,
		sid: &SessionId,
		cause: CloseCause,
	) -> Result<(), ResultSinkError> {
		let sid =
			authz::SessionId::parse(sid.as_str()).map_err(|_| ResultSinkError::Unavailable)?;
		let cause = match cause {
			CloseCause::Logout => RevocationCause::Logout,
			// FR-140: this notice carries no account state.
			CloseCause::AccountRemoval => RevocationCause::AccountDeactivation(None),
			CloseCause::PasswordRecovery => RevocationCause::PasswordRecovery,
			CloseCause::PasswordChange => RevocationCause::PasswordChange,
			CloseCause::Expiration => RevocationCause::SessionExpiration,
		};
		self.sessions
			.session_ended(&sid, cause)
			.await
			.map_err(|_| ResultSinkError::Unavailable)
	}

	fn return_location(&self, id: &PendingRequestId) -> String {
		format!("{RESUME_PATH}{}", id.as_str())
	}

	async fn logout_done(&self, id: &PendingRequestId) -> Result<(), ResultSinkError> {
		match self.requests.logout_done(id.as_str()).await {
			Ok(true) => Ok(()),
			Ok(false) => Err(ResultSinkError::RequestGone),
			Err(_) => Err(ResultSinkError::Unavailable),
		}
	}

	fn logout_return_location(&self, id: &PendingRequestId) -> String {
		format!("{LOGOUT_RETURN_PATH}{}", id.as_str())
	}
}
