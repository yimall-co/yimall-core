//! Receives a pending request and decides what happens next (US-001 and
//! US-002: FR-001 to FR-005, FR-006 to FR-021, BR-019, BR-023).

use super::decision::{BrowserAccount, Decision, Prefill, decide, decide_for_account};
use super::flow::{LoginFlow, RequestError};
use super::ports::{
	AccountStanding, AuthenticationOutcome, AuthenticationResult, NoUserResult, PendingRequest,
	PendingRequestId, Prompt, ResultSinkError,
};
use crate::authentication::domain::{
	EmailAddress, IdentifierHash, NewPendingLogin, PendingLogin, PendingLoginHandle, PendingStep,
	SlotCookie, Subject,
};

/// What the interface does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextStep {
	/// The outcome (a result or an error) was registered in the pending
	/// request: redirect the browser to the return point of `authorization`.
	ReturnToAuthorization,
	/// Show the login screen, optionally prefilled (FR-014, FR-016).
	Login { prefill: Option<EmailAddress> },
	/// Show the account selection (FR-010, FR-011).
	SelectAccount { accounts: Vec<AccountOption> },
	/// Only the second factor is missing (FR-092, and FR-027 after the
	/// password). The `pending` handle (a cookie, never in a body) carries the
	/// state to the second-factor flow, which completes it.
	SecondFactor { pending: PendingLoginHandle },
	/// Hand over to the self-registration (FR-094).
	SelfRegistration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountOption {
	pub sub: Subject,
	pub email: EmailAddress,
}

/// The user's pick in the account selection (FR-012, FR-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountChoice {
	/// An account with a valid session in the browser.
	Existing(Subject),
	/// «Use another account».
	Other,
}

/// The choice is not one of the sessions of the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChooseError {
	Request(RequestError),
	NotASession,
}

impl LoginFlow {
	/// US-001, US-002: reads the request and the sessions the browser proves
	/// with its slot cookies and decides (FR-005: with `prompt=none` it never
	/// asks for a screen). Only the slot cookies locate sessions (decision 12).
	pub async fn resolve(
		&self,
		id: &PendingRequestId,
		cookies: &[SlotCookie],
	) -> Result<NextStep, RequestError> {
		let request = self.load_request(id).await?;
		let accounts = self.browser_accounts(cookies).await?;
		let decision = decide(&request, &accounts, self.clock.now());
		self.apply(&request, &accounts, cookies, decision).await
	}

	/// FR-012, FR-013: the user picked an account in the selection.
	pub async fn choose_account(
		&self,
		id: &PendingRequestId,
		cookies: &[SlotCookie],
		choice: AccountChoice,
	) -> Result<NextStep, ChooseError> {
		let request = self.load_request(id).await.map_err(ChooseError::Request)?;
		let accounts = self
			.browser_accounts(cookies)
			.await
			.map_err(ChooseError::Request)?;
		let decision = match choice {
			AccountChoice::Other => Decision::Login(Prefill::Nothing),
			AccountChoice::Existing(sub) => {
				let account = accounts
					.iter()
					.find(|account| *account.sub() == sub)
					.ok_or(ChooseError::NotASession)?;
				decide_for_account(&request, account, self.clock.now())
			}
		};
		self.apply(&request, &accounts, cookies, decision)
			.await
			.map_err(ChooseError::Request)
	}

	/// FR-004: the user cancels in any screen of the flow.
	pub async fn cancel(&self, id: &PendingRequestId) -> Result<NextStep, RequestError> {
		self.load_request(id).await?;
		self.deliver(id, AuthenticationOutcome::NoUser(NoUserResult::Cancelled))
			.await?;
		Ok(NextStep::ReturnToAuthorization)
	}

	/// The valid sessions opened by the slot cookies whose account is active
	/// (glossary: a valid session belongs to an active account).
	async fn browser_accounts(
		&self,
		cookies: &[SlotCookie],
	) -> Result<Vec<BrowserAccount>, RequestError> {
		let now = self.clock.now();
		let sessions = self
			.sessions
			.valid_sessions_of_cookies(cookies, now)
			.await
			.map_err(|_| RequestError::Unavailable)?;
		let mut accounts = Vec::with_capacity(sessions.len());
		for session in sessions {
			let found = match self.bounded(self.directory.find(&session.sub)).await {
				Some(Ok(found)) => found,
				Some(Err(_)) | None => return Err(RequestError::Unavailable),
			};
			if let Some(summary) = found.filter(|s| s.standing == AccountStanding::Active) {
				accounts.push(BrowserAccount {
					session,
					email: summary.email,
				});
			}
		}
		Ok(accounts)
	}

	async fn apply(
		&self,
		request: &PendingRequest,
		accounts: &[BrowserAccount],
		cookies: &[SlotCookie],
		decision: Decision,
	) -> Result<NextStep, RequestError> {
		match decision {
			Decision::SelfRegistration => Ok(NextStep::SelfRegistration),
			Decision::Fail(result) => {
				self.deliver(&request.id, AuthenticationOutcome::NoUser(result))
					.await?;
				Ok(NextStep::ReturnToAuthorization)
			}
			Decision::Login(prefill) => Ok(NextStep::Login {
				prefill: match prefill {
					Prefill::Nothing => None,
					Prefill::Email(email) => Some(email),
					Prefill::Account(sub) => self.email_of(&sub).await?,
				},
			}),
			Decision::SelectAccount => Ok(NextStep::SelectAccount {
				accounts: accounts
					.iter()
					.map(|account| AccountOption {
						sub: account.sub().clone(),
						email: account.email.clone(),
					})
					.collect(),
			}),
			Decision::RaiseAcr(account) => {
				// FR-092: with a factor only the second factor is asked; FR-017:
				// without one the password is asked again before enrolling.
				match self
					.bounded(self.directory.has_second_factor(account.sub()))
					.await
				{
					Some(Ok(true)) => self.begin_step_up(request, &account).await,
					Some(Ok(false)) => Ok(NextStep::Login {
						prefill: Some(account.email),
					}),
					Some(Err(_)) | None => Err(RequestError::Unavailable),
				}
			}
			Decision::Complete(account) => self.reuse_session(request, &account, cookies).await,
		}
	}

	/// FR-092: the session is valid with `pwd`, the account has a factor and the
	/// request asks `mfa`: only the second factor is asked. A pending login
	/// bound to the request, to the session's browser and to that very session
	/// carries the state; completing it steps the session up (no new session,
	/// `auth_time` unchanged).
	async fn begin_step_up(
		&self,
		request: &PendingRequest,
		account: &BrowserAccount,
	) -> Result<NextStep, RequestError> {
		let handle = PendingLoginHandle::generate().map_err(|_| RequestError::Unavailable)?;
		let pending = PendingLogin::begin(
			NewPendingLogin {
				hash: handle.hash(),
				request_id: request.id.as_str().to_owned(),
				sub: account.sub().clone(),
				identifier: IdentifierHash::of(account.email.as_str()),
				browser: account.session.browser.clone(),
				remember: account.session.remember,
				close_session: None,
				step: PendingStep::SecondFactor,
				step_up: Some(account.sid().clone()),
			},
			self.clock.now(),
		);
		let unavailable = |_| RequestError::Unavailable;
		let mut tx = self.unit_of_work.begin().await.map_err(unavailable)?;
		tx.pending_logins()
			.save(&pending)
			.await
			.map_err(unavailable)?;
		tx.commit().await.map_err(unavailable)?;
		Ok(NextStep::SecondFactor { pending: handle })
	}

	/// FR-007: SSO. The session is used (its idle limit restarts) and its
	/// result is handed back. If it stopped being valid in the meantime the
	/// flow falls back to the login (or `login_required` with `prompt=none`).
	async fn reuse_session(
		&self,
		request: &PendingRequest,
		account: &BrowserAccount,
		cookies: &[SlotCookie],
	) -> Result<NextStep, RequestError> {
		let now = self.clock.now();
		let mut tx = self
			.unit_of_work
			.begin()
			.await
			.map_err(|_| RequestError::Unavailable)?;
		let unavailable = |_| RequestError::Unavailable;
		tx.sessions()
			.lock_browser(&account.session.browser)
			.await
			.map_err(unavailable)?;
		let found = tx
			.sessions()
			.find_by_id(account.sid())
			.await
			.map_err(unavailable)?;
		// The cookie is the credential: if the session was re-authenticated in
		// the meantime (rotated cookie) or closed, the presented one is stale.
		let found = found.filter(|session| cookies.iter().any(|cookie| cookie.opens(session)));
		let touched = match found {
			Some(mut session) => match session.touch(now) {
				Ok(()) => {
					tx.sessions().save(&session).await.map_err(unavailable)?;
					Some(session)
				}
				Err(_) => None,
			},
			None => None,
		};
		let Some(session) = touched else {
			drop(tx);
			return if request.prompt.contains(Prompt::None) {
				self.deliver(
					&request.id,
					AuthenticationOutcome::NoUser(NoUserResult::LoginRequired),
				)
				.await?;
				Ok(NextStep::ReturnToAuthorization)
			} else {
				Ok(NextStep::Login {
					prefill: Some(account.email.clone()),
				})
			};
		};
		tx.commit().await.map_err(unavailable)?;
		self.deliver(
			&request.id,
			AuthenticationOutcome::Authenticated(AuthenticationResult {
				sub: session.sub().clone(),
				auth_time: session.auth_time(),
				acr: session.acr(),
				sid: session.sid().clone(),
			}),
		)
		.await?;
		Ok(NextStep::ReturnToAuthorization)
	}

	/// Registers the outcome in the pending request (FR-003, FR-004, FR-005).
	pub(super) async fn deliver(
		&self,
		id: &PendingRequestId,
		outcome: AuthenticationOutcome,
	) -> Result<(), RequestError> {
		match self.bounded(self.results.deliver(id, outcome)).await {
			Some(Ok(())) => Ok(()),
			Some(Err(ResultSinkError::RequestGone)) => Err(RequestError::NotFound),
			Some(Err(ResultSinkError::Unavailable)) | None => Err(RequestError::Unavailable),
		}
	}
}
