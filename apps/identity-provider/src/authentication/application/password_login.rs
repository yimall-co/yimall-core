//! Login with identifier and password, with the lockout (US-003 and US-010:
//! FR-022 to FR-028, FR-070, FR-071, FR-046, FR-047, FR-050, BR-001, BR-003,
//! BR-004, BR-005, BR-011, BR-012).
//!
//! A refused password is audited locally (`credentials_rejected`) in the same
//! transaction as its failure counter; it is **not** published:
//! `identity-and-accounts` already publishes `credentials_rejected` (decision
//! 3). The lockout that follows the tenth failure and the successful login are
//! audited and published (FR-085, FR-106).

use super::account_removal::NotKept;
use super::audit_trail::fact_event;
use super::flow::{LoginFlow, RequestError, Who};
use super::lockout::record_failure;
use super::ports::{
	AccountStanding, AuthenticationOutcome, AuthenticationResult, PasswordVerification,
	PendingRequestId, SessionView,
};
use super::session_issue::{IssueSession, Issued, check_capacity, issue_session};
use crate::authentication::domain::{
	Acr, AttemptKey, AuditKind, BrowserIdHash, EmailAddress, IdentifierHash, LockoutPolicy,
	NewPendingLogin, PendingLogin, PendingLoginHandle, PendingStep, RequestContext, SecretText,
	SessionCookie, SessionId, SessionSlot, SlotCookie, Subject,
};
use crate::shared_kernel::Timestamp;

/// What the user submitted (FR-022).
#[derive(Debug, Clone)]
pub struct LoginCommand {
	pub request_id: PendingRequestId,
	/// As typed; it may be empty or not an email (it then fails like any other
	/// wrong credential, FR-024).
	pub identifier: String,
	pub password: SecretText,
	/// «Remember me» (BR-006).
	pub remember: bool,
	/// The session the user chose to close because the browser holds 5
	/// (FR-050).
	pub close_session: Option<SessionId>,
	/// Groups the sessions of the browser (BR-007); it never authenticates.
	pub browser: BrowserIdHash,
	/// The request came without that identifier: the service assigns it now
	/// (FR-110).
	pub browser_assigned: bool,
	/// The session cookies the request presents: their slots are taken even if
	/// the browser cookie is missing or new (decision 17).
	pub session_cookies: Vec<SlotCookie>,
	/// IP and user agent of the request. The IP is required: the lockout counts
	/// per (identifier, IP) pair (BR-011).
	pub context: RequestContext,
}

#[derive(Debug)]
pub enum LoginOutcome {
	/// Authenticated with `pwd`; the result was handed back to `authorization`
	/// and the browser receives the new session cookie (FR-026, FR-046).
	Authenticated {
		session_cookie: SessionCookie,
		/// The slot of the session in the browser: its cookie is
		/// `__Host-idp_session_<slot>` (decision 12).
		slot: SessionSlot,
		/// First authentication with credentials from this browser for the
		/// account (FR-073); the notice itself belongs to a later task.
		new_browser: bool,
	},
	/// The account has a second factor: it must be asked (FR-027). No session
	/// exists yet; the handle (a cookie) carries the verified account to the
	/// second-factor steps (US-004).
	SecondFactorRequired { pending: PendingLoginHandle },
	/// The request asks for `mfa` and the account has no factor: enroll one
	/// (FR-028, US-005). Same handle as above.
	EnrollmentRequired { pending: PendingLoginHandle },
}

/// One of the sessions the user can close to free a slot (FR-050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSession {
	pub sid: SessionId,
	pub email: Option<EmailAddress>,
}

#[derive(Debug)]
pub enum LoginError {
	/// The pending request does not exist or expired (FR-002).
	RequestNotFound,
	/// The pair is blocked: no credential was checked (FR-071). `Retry-After`
	/// is always 300 (BR-011); `remaining_secs` is for the screen.
	Blocked { remaining_secs: u64 },
	/// «Credenciales incorrectas» for every cause (FR-024, BR-012).
	InvalidCredentials,
	/// Correct password of a deactivated or pending-deletion account (FR-025).
	AccountDisabled,
	/// The browser holds 5 valid sessions of other accounts (FR-050).
	SessionLimitReached { sessions: Vec<OpenSession> },
	/// Without the client IP the limit cannot be applied: fail closed.
	SourceIpUnknown,
	/// A dependency or the storage failed (FR-089, FR-090): error page.
	Unavailable,
}

impl From<RequestError> for LoginError {
	fn from(error: RequestError) -> Self {
		match error {
			RequestError::NotFound => Self::RequestNotFound,
			RequestError::Unavailable => Self::Unavailable,
		}
	}
}

impl LoginFlow {
	pub async fn login(&self, command: LoginCommand) -> Result<LoginOutcome, LoginError> {
		let result = self.attempt(&command).await;
		// FR-110: an issued session already moved the presented ones in its own
		// transaction; an identifier assigned without one moves them here.
		if command.browser_assigned && !matches!(result, Ok(LoginOutcome::Authenticated { .. })) {
			self.adopt_sessions(&command.browser, &command.session_cookies)
				.await?;
		}
		result
	}

	async fn attempt(&self, command: &LoginCommand) -> Result<LoginOutcome, LoginError> {
		let request = self.load_request(&command.request_id).await?;
		let ip = command.context.ip().ok_or(LoginError::SourceIpUnknown)?;
		let key = AttemptKey::of(&command.identifier, ip);
		let now = self.clock.now();

		// FR-071: a blocked pair is rejected without checking credentials.
		let blocked = self
			.lockout
			.blocked_until(&key, now)
			.await
			.map_err(|_| LoginError::Unavailable)?;
		if let Some(until) = blocked {
			return Err(LoginError::Blocked {
				remaining_secs: LockoutPolicy::remaining_secs(until, now),
			});
		}

		// Section 13: an empty identifier or password is a failure without
		// asking `identity-and-accounts`.
		let verification =
			if command.identifier.trim().is_empty() || command.password.expose().is_empty() {
				PasswordVerification::Rejected
			} else {
				self.bounded(self.passwords.verify(
					&command.identifier,
					&command.password,
					&command.context,
				))
				.await
				.unwrap_or(PasswordVerification::Unavailable)
			};

		let (sub, standing) = match verification {
			PasswordVerification::Unavailable => return Err(LoginError::Unavailable),
			PasswordVerification::Rejected => {
				let now = self.clock.now();
				let rejection = fact_event(
					AuditKind::CredentialsRejected,
					None,
					request.client_id.as_deref(),
					None,
					&command.context,
					now,
				);
				let blocked = record_failure(self.unit_of_work.as_ref(), &key, now, rejection)
					.await
					.map_err(|_| LoginError::Unavailable)?;
				if blocked.is_some() {
					// FR-072: the account of the identifier, if there is one,
					// is told that the pair was blocked.
					self.notify_lockout(
						&command.identifier,
						Who {
							sub: None,
							client_id: request.client_id.as_deref(),
							context: &command.context,
						},
					)
					.await;
				}
				return Err(LoginError::InvalidCredentials);
			}
			PasswordVerification::Verified { sub, standing } => (sub, standing),
		};
		if standing != AccountStanding::Active {
			return Err(LoginError::AccountDisabled);
		}

		// FR-027, FR-028: a factor is always asked; `mfa` without factor enrolls.
		let has_factor = match self.bounded(self.directory.has_second_factor(&sub)).await {
			Some(Ok(has_factor)) => has_factor,
			Some(Err(_)) | None => return Err(LoginError::Unavailable),
		};
		if has_factor {
			return self
				.begin_pending(command, sub, PendingStep::SecondFactor, now)
				.await;
		}
		if request.acr_values.contains(&Acr::Mfa) {
			return self
				.begin_pending(command, sub, PendingStep::Enrollment, now)
				.await;
		}
		self.authenticate_with_password(command, sub, request.client_id.as_deref(), now)
			.await
	}

	/// FR-027, FR-028: the password is right but the authentication is not
	/// complete. Nothing authenticates yet: only a short-lived pending login is
	/// stored. The browser limit is checked now, before a code is spent on it
	/// (FR-050).
	async fn begin_pending(
		&self,
		command: &LoginCommand,
		sub: Subject,
		step: PendingStep,
		password_at: Timestamp,
	) -> Result<LoginOutcome, LoginError> {
		let presented = self.presented(&command.session_cookies).await?;
		let now = self.clock.now();
		let mut tx = self
			.unit_of_work
			.begin()
			.await
			.map_err(|_| LoginError::Unavailable)?;
		let full = check_capacity(
			tx.as_mut(),
			&sub,
			&command.browser,
			&presented,
			command.close_session.as_ref(),
			now,
		)
		.await
		.map_err(|_| LoginError::Unavailable)?;
		if let Some(views) = full {
			drop(tx);
			return Err(LoginError::SessionLimitReached {
				sessions: self.describe(views).await?,
			});
		}
		let handle = PendingLoginHandle::generate().map_err(|_| LoginError::Unavailable)?;
		let pending = PendingLogin::begin(
			NewPendingLogin {
				hash: handle.hash(),
				request_id: command.request_id.as_str().to_owned(),
				sub,
				identifier: IdentifierHash::of(&command.identifier),
				browser: command.browser.clone(),
				remember: command.remember,
				close_session: command.close_session.clone(),
				step,
				step_up: None,
			},
			// When the password was checked: a change after that discards it.
			password_at,
		);
		tx.pending_logins()
			.save(&pending)
			.await
			.map_err(|_| LoginError::Unavailable)?;
		tx.commit().await.map_err(|_| LoginError::Unavailable)?;
		Ok(match step {
			PendingStep::SecondFactor => LoginOutcome::SecondFactorRequired { pending: handle },
			PendingStep::Enrollment => LoginOutcome::EnrollmentRequired { pending: handle },
		})
	}

	/// FR-026: complete `pwd` authentication: session, known browser and the
	/// result for `authorization`.
	async fn authenticate_with_password(
		&self,
		command: &LoginCommand,
		sub: Subject,
		client_id: Option<&str>,
		password_at: Timestamp,
	) -> Result<LoginOutcome, LoginError> {
		let presented = self.presented(&command.session_cookies).await?;
		let now = self.clock.now();
		let mut tx = self
			.unit_of_work
			.begin()
			.await
			.map_err(|_| LoginError::Unavailable)?;
		let issued = issue_session(
			tx.as_mut(),
			IssueSession {
				sub,
				acr: Acr::Pwd,
				remember: command.remember,
				browser: command.browser.clone(),
				browser_assigned: command.browser_assigned,
				presented,
				context: command.context.clone(),
				close_session: command.close_session.clone(),
				client_id: client_id.map(str::to_owned),
			},
			now,
		)
		.await
		.map_err(|_| LoginError::Unavailable)?;
		let (session, cookie, new_browser) = match issued {
			Issued::Ready {
				session,
				cookie,
				new_browser,
			} => (session, cookie, new_browser),
			Issued::LimitReached(views) => {
				drop(tx);
				return Err(LoginError::SessionLimitReached {
					sessions: self.describe(views).await?,
				});
			}
		};
		tx.commit().await.map_err(|_| LoginError::Unavailable)?;
		self.keep_if_active(&session, Some(password_at))
			.await
			.map_err(|refusal| match refusal {
				NotKept::AccountRemoved => LoginError::AccountDisabled,
				NotKept::PasswordChanged => LoginError::InvalidCredentials,
				NotKept::Unavailable => LoginError::Unavailable,
			})?;
		self.deliver(
			&command.request_id,
			AuthenticationOutcome::Authenticated(AuthenticationResult {
				sub: session.sub().clone(),
				auth_time: session.auth_time(),
				acr: session.acr(),
				sid: session.sid().clone(),
			}),
		)
		.await?;
		if new_browser {
			// FR-073: fail open, the result was already handed over.
			self.notify_new_browser(
				session.sub(),
				Who {
					sub: Some(session.sub()),
					client_id,
					context: &command.context,
				},
			)
			.await;
		}
		Ok(LoginOutcome::Authenticated {
			session_cookie: cookie,
			slot: session.slot(),
			new_browser,
		})
	}

	/// Adds the email of each account so the user can tell the sessions apart.
	pub(super) async fn describe(
		&self,
		views: Vec<SessionView>,
	) -> Result<Vec<OpenSession>, LoginError> {
		let mut sessions = Vec::with_capacity(views.len());
		for view in views {
			let email = self.email_of(&view.sub).await?;
			sessions.push(OpenSession {
				sid: view.sid,
				email,
			});
		}
		Ok(sessions)
	}
}
