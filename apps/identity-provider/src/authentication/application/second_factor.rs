//! Second factor and factor enrollment of a login (US-004 and US-005: FR-029
//! to FR-045, BR-001, BR-004, BR-005, BR-008, BR-009, BR-011, BR-017, BR-029).
//!
//! Both start from a **pending login**: the password was right and the account
//! needs a second factor (FR-027) or must enroll one (FR-028). The handle of
//! that state arrives as a cookie and is bound to the pending request and to
//! the browser. Completing either path opens the session with `acr` `mfa` and
//! `amr` `["pwd","otp","mfa"]` (BR-005) through the same use case as the
//! password login, and consumes the handle.
//!
//! Failed codes count for the same (identifier, IP) pair as the password
//! failures (FR-070, BR-011). Each refused code is audited in the same
//! transaction as its counter: a refused TOTP stays local (identity publishes
//! `totp_rejected`, decision 3), a refused email or backup code is published
//! (nobody else sees it). The login, the enrollment and the backup codes are
//! audited and published too (FR-085, FR-106).

use std::sync::Arc;

use super::account_removal::NotKept;
use super::audit_trail::{fact_event, login_event, record, record_alone};
use super::email_codes::{EmailCodes, IssueError};
use super::flow::{LoginFlow, RequestError, Who};
use super::lockout::record_failure;
use super::password_login::OpenSession;
use super::ports::{
	AccountStanding, AccountSummary, AuthenticationOutcome, AuthenticationResult, CodeHasher,
	CodeVerdict, EmailSender, FactorKind, FactorsError, PendingRequestId, SecondFactorGateway,
	SecurityNotice, TotpEnrollment,
};
use super::session_issue::{IssueSession, Issued, issue_session};
use crate::authentication::domain::{
	Acr, AttemptKey, AuditKind, BrowserIdHash, CodePurpose, LockoutPolicy, PendingLogin,
	PendingLoginHandle, PendingStep, RequestContext, SecretText, SessionCookie, SessionId,
	SessionSlot, SlotCookie, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Everything the second-factor use cases need besides the login flow.
pub struct SecondFactorPorts {
	pub base: LoginFlow,
	pub gateway: Arc<dyn SecondFactorGateway>,
	pub mailer: Arc<dyn EmailSender>,
	pub hasher: Arc<dyn CodeHasher>,
}

/// Use cases of US-004 and US-005. Cloning it is cheap.
#[derive(Clone)]
pub struct SecondFactorFlow {
	base: LoginFlow,
	gateway: Arc<dyn SecondFactorGateway>,
	codes: EmailCodes,
}

/// Who asks: the pending request, the handle of the pending login, the browser
/// and the origin of the request. The handle alone opens nothing.
#[derive(Debug, Clone)]
pub struct StepContext {
	pub request_id: PendingRequestId,
	pub handle: PendingLoginHandle,
	pub browser: BrowserIdHash,
	/// The session cookies the request presents: their slots are taken even if
	/// the browser cookie is missing or new (decision 17).
	pub session_cookies: Vec<SlotCookie>,
	/// IP and user agent. The IP is required: failures count per pair.
	pub context: RequestContext,
}

/// A kind of code the user can present in the second factor (FR-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondFactorKind {
	Totp,
	EmailCode,
	BackupCode,
}

/// What the screen of the second factor offers (FR-029).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactorOptions {
	/// The enrolled factors.
	pub factors: Vec<FactorKind>,
	/// A backup code is always offered next to an enrolled factor. Doubt
	/// (FR-029 says "if they have them"): `identity-and-accounts` offers no
	/// query for the unused backup codes, so their presence is not checked.
	pub backup_code: bool,
}

/// A code was sent by email (FR-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeSent {
	pub expires_at: Timestamp,
}

/// The user is authenticated with `mfa`.
#[derive(Debug)]
pub struct Completed {
	pub session_cookie: SessionCookie,
	pub slot: SessionSlot,
	pub new_browser: bool,
	/// «Remember me», chosen at the password step: the cookie lifetime.
	pub remember: bool,
}

/// A factor was enrolled and the user authenticated (FR-044, FR-045).
#[derive(Debug)]
pub struct Enrolled {
	pub completed: Completed,
	/// The 10 backup codes, shown once.
	pub backup_codes: Vec<SecretText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
	/// The pending request does not exist or expired (FR-002).
	RequestNotFound,
	/// The pending login is missing, expired, consumed, of another request or
	/// browser, or of another step: the password must be entered again.
	PendingInvalid,
	/// The pair is blocked: no credential was checked (FR-071).
	Blocked { remaining_secs: u64 },
	/// The code is wrong, expired or used: one reason for all (FR-033, FR-034).
	InvalidCode,
	/// The account is not active any more (section 13 concurrency).
	AccountDisabled,
	/// The email provider did not accept the code (FR-039, BR-017). `factors`
	/// are the other ways to go on.
	CodeNotSent { factors: Vec<FactorKind> },
	/// 3 sends in 15 minutes (FR-032): when another can be asked.
	SendLimited {
		retry_at: Timestamp,
		retry_after_secs: u64,
	},
	/// The account has not enrolled that factor.
	FactorNotAvailable,
	/// The account already has a TOTP factor.
	AlreadyEnrolled,
	/// A TOTP confirmation without an enrollment in progress.
	EnrollmentNotStarted,
	/// The browser holds 5 valid sessions of other accounts (FR-050).
	SessionLimitReached { sessions: Vec<OpenSession> },
	/// Without the client IP the limit cannot be applied: fail closed.
	SourceIpUnknown,
	/// A dependency or the storage failed (FR-089, BR-017): error page.
	Unavailable,
}

impl From<RequestError> for StepError {
	fn from(error: RequestError) -> Self {
		match error {
			RequestError::NotFound => Self::RequestNotFound,
			RequestError::Unavailable => Self::Unavailable,
		}
	}
}

fn storage(_: DomainError) -> StepError {
	StepError::Unavailable
}

fn factors_failure(error: FactorsError) -> StepError {
	match error {
		FactorsError::AccountNotActive => StepError::AccountDisabled,
		FactorsError::AlreadyEnrolled => StepError::AlreadyEnrolled,
		FactorsError::NoPendingEnrollment => StepError::EnrollmentNotStarted,
		FactorsError::Unavailable => StepError::Unavailable,
	}
}

/// A pending login that passed every check of one step.
struct Loaded {
	pending: PendingLogin,
	account: AccountSummary,
	/// The `client_id` of the pending request, for the audit (FR-086).
	client_id: Option<String>,
}

impl SecondFactorFlow {
	pub fn new(ports: SecondFactorPorts) -> Self {
		let codes = EmailCodes::new(&ports.base, ports.mailer, ports.hasher);
		Self {
			base: ports.base,
			gateway: ports.gateway,
			codes,
		}
	}

	/// FR-029: the factors the user can use.
	pub async fn options(&self, ctx: &StepContext) -> Result<FactorOptions, StepError> {
		let loaded = self.load(ctx, PendingStep::SecondFactor).await?;
		let factors = self.enrolled(loaded.pending.sub()).await?;
		Ok(FactorOptions {
			backup_code: !factors.is_empty(),
			factors,
		})
	}

	/// FR-030 to FR-032, FR-039: sends a 6-digit code to the email of the
	/// account, for the second factor or for the enrollment of the email
	/// factor.
	pub async fn send_code(
		&self,
		ctx: &StepContext,
		step: PendingStep,
	) -> Result<CodeSent, StepError> {
		let loaded = self.load(ctx, step).await?;
		let sub = loaded.pending.sub().clone();
		let (purpose, others) = match step {
			PendingStep::SecondFactor => {
				let enrolled = self.enrolled(&sub).await?;
				if !enrolled.contains(&FactorKind::Email) {
					return Err(StepError::FactorNotAvailable);
				}
				let others = enrolled
					.into_iter()
					.filter(|kind| *kind != FactorKind::Email)
					.collect();
				(CodePurpose::SecondFactor, others)
			}
			PendingStep::Enrollment => (CodePurpose::Enrollment, vec![FactorKind::Totp]),
		};
		self.issue_and_send(&loaded.account, purpose, others).await
	}

	/// FR-035 to FR-038: checks the second factor and opens the session.
	pub async fn verify(
		&self,
		ctx: &StepContext,
		kind: SecondFactorKind,
		code: &SecretText,
	) -> Result<Completed, StepError> {
		let loaded = self.load(ctx, PendingStep::SecondFactor).await?;
		let key = self.guard(&loaded, ctx).await?;
		let verdict = if code.expose().trim().is_empty() {
			CodeVerdict::Rejected
		} else {
			let sub = loaded.pending.sub();
			match kind {
				SecondFactorKind::Totp => {
					self.bounded_gateway(self.gateway.verify_totp(sub, code, &ctx.context))
						.await?
				}
				SecondFactorKind::BackupCode => {
					self.bounded_gateway(self.gateway.use_backup_code(sub, code, &ctx.context))
						.await?
				}
				SecondFactorKind::EmailCode => {
					self.check_email_code(sub, CodePurpose::SecondFactor, code)
						.await?
				}
			}
		};
		let rejected = match kind {
			SecondFactorKind::Totp => AuditKind::TotpRejected,
			SecondFactorKind::BackupCode => AuditKind::BackupCodeRejected,
			SecondFactorKind::EmailCode => AuditKind::EmailCodeRejected,
		};
		self.settle(verdict, &key, &loaded, ctx, rejected, "second_factor")
			.await?;
		self.complete(&loaded.pending, ctx, loaded.client_id.as_deref())
			.await
	}

	/// FR-041: starts a TOTP enrollment; the secret and the URI of the QR code
	/// are returned once.
	pub async fn begin_totp(&self, ctx: &StepContext) -> Result<TotpEnrollment, StepError> {
		let loaded = self.load(ctx, PendingStep::Enrollment).await?;
		self.bounded_gateway(self.gateway.begin_totp_enrollment(loaded.pending.sub()))
			.await
	}

	/// FR-042 to FR-045: confirms the enrollment with a code, stores the factor,
	/// generates the backup codes and opens the session.
	pub async fn confirm_enrollment(
		&self,
		ctx: &StepContext,
		kind: FactorKind,
		code: &SecretText,
	) -> Result<Enrolled, StepError> {
		let loaded = self.load(ctx, PendingStep::Enrollment).await?;
		let key = self.guard(&loaded, ctx).await?;
		let sub = loaded.pending.sub();
		let verdict = if code.expose().trim().is_empty() {
			CodeVerdict::Rejected
		} else {
			match kind {
				FactorKind::Totp => {
					self.bounded_gateway(self.gateway.confirm_totp(sub, code, &ctx.context))
						.await?
				}
				FactorKind::Email => {
					let verdict = self
						.check_email_code(sub, CodePurpose::Enrollment, code)
						.await?;
					if verdict == CodeVerdict::Accepted {
						self.bounded_gateway(self.gateway.store_email_factor(sub, &ctx.context))
							.await?;
					}
					verdict
				}
			}
		};
		let rejected = match kind {
			FactorKind::Totp => AuditKind::TotpRejected,
			FactorKind::Email => AuditKind::EmailCodeRejected,
		};
		self.settle(verdict, &key, &loaded, ctx, rejected, "enrollment")
			.await?;
		// FR-085: the factor is stored. The state change lives in
		// `identity-and-accounts`, so the event is its own transaction; if it
		// cannot be written the login fails closed (the factor stays).
		let factor = match kind {
			FactorKind::Totp => "totp",
			FactorKind::Email => "email",
		};
		let at = self.base.clock.now();
		record_alone(
			&self.base.unit_of_work,
			fact_event(
				AuditKind::FactorEnrolled,
				Some(sub),
				loaded.client_id.as_deref(),
				Some(factor),
				&ctx.context,
				at,
			),
		)
		.await
		.map_err(storage)?;
		// FR-075: the factor is stored; the account is told, fail open.
		self.base
			.notify(
				&loaded.account.email,
				SecurityNotice::FactorEnrolled,
				Who {
					sub: Some(sub),
					client_id: loaded.client_id.as_deref(),
					context: &ctx.context,
				},
			)
			.await;
		// The factor is stored. From here on the handle cannot be reused: a
		// retry would find an account that already has a factor.
		let finished = async {
			let backup_codes = self
				.bounded_gateway(self.gateway.generate_backup_codes(sub, &ctx.context))
				.await?;
			record_alone(
				&self.base.unit_of_work,
				fact_event(
					AuditKind::BackupCodesIssued,
					Some(sub),
					loaded.client_id.as_deref(),
					None,
					&ctx.context,
					self.base.clock.now(),
				),
			)
			.await
			.map_err(storage)?;
			let completed = self
				.complete(&loaded.pending, ctx, loaded.client_id.as_deref())
				.await?;
			Ok(Enrolled {
				completed,
				backup_codes,
			})
		}
		.await;
		if finished.is_err() {
			self.discard(loaded.pending.hash()).await;
		}
		finished
	}

	// --- shared steps ---

	/// The pending request exists, the handle opens a live pending login of
	/// this request and browser for this step, and the account is active.
	async fn load(&self, ctx: &StepContext, step: PendingStep) -> Result<Loaded, StepError> {
		let request = self.base.load_request(&ctx.request_id).await?;
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		let found = tx
			.pending_logins()
			.find(&ctx.handle.hash())
			.await
			.map_err(storage)?;
		drop(tx);
		let pending = found
			.filter(|pending| {
				pending.is_valid_at(now)
					&& pending.belongs_to(ctx.request_id.as_str(), &ctx.browser)
					&& pending.step() == step
			})
			.ok_or(StepError::PendingInvalid)?;
		let account = match self
			.base
			.bounded(self.base.directory.find(pending.sub()))
			.await
		{
			Some(Ok(Some(account))) => account,
			Some(Ok(None)) => return Err(StepError::PendingInvalid),
			Some(Err(_)) | None => return Err(StepError::Unavailable),
		};
		if account.standing != AccountStanding::Active {
			return Err(StepError::AccountDisabled);
		}
		// The password it passed is not the one of the account any more: no code
		// is spent on it, even if the notice of the change did not arrive.
		if account.password_changed_since(pending.created_at()) {
			return Err(StepError::PendingInvalid);
		}
		Ok(Loaded {
			pending,
			account,
			client_id: request.client_id,
		})
	}

	/// FR-071: a blocked pair is rejected without checking any code.
	async fn guard(&self, loaded: &Loaded, ctx: &StepContext) -> Result<AttemptKey, StepError> {
		let ip = ctx.context.ip().ok_or(StepError::SourceIpUnknown)?;
		let key = AttemptKey::new(loaded.pending.identifier().clone(), ip);
		let now = self.base.clock.now();
		let blocked = self
			.base
			.lockout
			.blocked_until(&key, now)
			.await
			.map_err(storage)?;
		match blocked {
			Some(until) => Err(StepError::Blocked {
				remaining_secs: LockoutPolicy::remaining_secs(until, now),
			}),
			None => Ok(key),
		}
	}

	/// A rejected code is a failure of the pair (FR-070), audited in the same
	/// transaction as its counter; an accepted one goes on. The failure that
	/// blocks the pair tells the account (FR-072).
	async fn settle(
		&self,
		verdict: CodeVerdict,
		key: &AttemptKey,
		loaded: &Loaded,
		ctx: &StepContext,
		rejected: AuditKind,
		cause: &str,
	) -> Result<(), StepError> {
		match verdict {
			CodeVerdict::Accepted => Ok(()),
			CodeVerdict::Rejected => {
				let now = self.base.clock.now();
				let rejection = fact_event(
					rejected,
					Some(loaded.pending.sub()),
					loaded.client_id.as_deref(),
					Some(cause),
					&ctx.context,
					now,
				);
				let blocked = record_failure(self.base.unit_of_work.as_ref(), key, now, rejection)
					.await
					.map_err(storage)?;
				if blocked.is_some() {
					self.base
						.notify(
							&loaded.account.email,
							SecurityNotice::Lockout,
							Who {
								sub: Some(loaded.pending.sub()),
								client_id: loaded.client_id.as_deref(),
								context: &ctx.context,
							},
						)
						.await;
				}
				Err(StepError::InvalidCode)
			}
		}
	}

	async fn enrolled(&self, sub: &Subject) -> Result<Vec<FactorKind>, StepError> {
		self.bounded_gateway(self.gateway.enrolled(sub)).await
	}

	/// A call to `identity-and-accounts` that does not answer in 2 seconds is
	/// down (BR-029, FR-089).
	async fn bounded_gateway<T>(
		&self,
		call: impl std::future::Future<Output = Result<T, FactorsError>>,
	) -> Result<T, StepError> {
		match self.base.bounded(call).await {
			Some(Ok(value)) => Ok(value),
			Some(Err(error)) => Err(factors_failure(error)),
			None => Err(StepError::Unavailable),
		}
	}

	/// Consumes the pending login and opens the session with `mfa` (BR-005),
	/// then hands the result back to `authorization` (FR-003).
	async fn complete(
		&self,
		pending: &PendingLogin,
		ctx: &StepContext,
		client_id: Option<&str>,
	) -> Result<Completed, StepError> {
		if let Some(sid) = pending.step_up() {
			return self.complete_step_up(pending, sid, ctx, client_id).await;
		}
		let presented = self.base.presented(&ctx.session_cookies).await?;
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		// Single use: only the one that deletes the row authenticates.
		if !tx
			.pending_logins()
			.delete(pending.hash())
			.await
			.map_err(storage)?
		{
			return Err(StepError::PendingInvalid);
		}
		let issued = issue_session(
			tx.as_mut(),
			IssueSession {
				sub: pending.sub().clone(),
				acr: Acr::Mfa,
				remember: pending.remember(),
				browser: pending.browser().clone(),
				// The second factor needs the browser cookie: none is assigned.
				browser_assigned: false,
				presented,
				context: ctx.context.clone(),
				close_session: pending.close_session().cloned(),
				client_id: client_id.map(str::to_owned),
			},
			now,
		)
		.await
		.map_err(storage)?;
		let (session, cookie, new_browser) = match issued {
			Issued::Ready {
				session,
				cookie,
				new_browser,
			} => (session, cookie, new_browser),
			Issued::LimitReached(views) => {
				// Rolling back keeps the pending login alive for a retry.
				drop(tx);
				let sessions = self
					.base
					.describe(views)
					.await
					.map_err(|_| StepError::Unavailable)?;
				return Err(StepError::SessionLimitReached { sessions });
			}
		};
		tx.commit().await.map_err(storage)?;
		self.base
			.keep_if_active(&session, Some(pending.created_at()))
			.await
			.map_err(|refusal| match refusal {
				NotKept::AccountRemoved => StepError::AccountDisabled,
				NotKept::PasswordChanged => StepError::PendingInvalid,
				NotKept::Unavailable => StepError::Unavailable,
			})?;
		self.base
			.deliver(
				&ctx.request_id,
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
			self.base
				.notify_new_browser(
					session.sub(),
					Who {
						sub: Some(session.sub()),
						client_id,
						context: &ctx.context,
					},
				)
				.await;
		}
		Ok(Completed {
			session_cookie: cookie,
			slot: session.slot(),
			new_browser,
			remember: pending.remember(),
		})
	}

	/// FR-092: the second factor of a `pwd` session was verified. The session
	/// goes to `mfa` keeping its `sid`, slot, creation instant and `auth_time`;
	/// its cookie value rotates. Only the one that deletes the pending login
	/// steps it up. If the session is gone, expired, of another account or
	/// browser, or already `mfa`, nothing changes and the user starts again.
	async fn complete_step_up(
		&self,
		pending: &PendingLogin,
		sid: &SessionId,
		ctx: &StepContext,
		client_id: Option<&str>,
	) -> Result<Completed, StepError> {
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		// The pending login before the browser, like every closing: in the other
		// order the two would wait for each other.
		if !tx
			.pending_logins()
			.delete(pending.hash())
			.await
			.map_err(storage)?
		{
			return Err(StepError::PendingInvalid);
		}
		tx.sessions()
			.lock_browser(pending.browser())
			.await
			.map_err(storage)?;
		let mut session = tx
			.sessions()
			.find_by_id(sid)
			.await
			.map_err(storage)?
			.filter(|session| {
				session.sub() == pending.sub() && session.browser().matches(pending.browser())
			})
			.ok_or(StepError::PendingInvalid)?;
		let cookie = SessionCookie::generate().map_err(|_| StepError::Unavailable)?;
		session
			.step_up(cookie.hash(), now)
			.map_err(|_| StepError::PendingInvalid)?;
		tx.sessions().save(&session).await.map_err(storage)?;
		// FR-085: the step-up completes an authentication with credentials.
		record(
			tx.as_mut(),
			login_event(&session, client_id, &ctx.context, now),
		)
		.await
		.map_err(storage)?;
		tx.commit().await.map_err(storage)?;
		self.base
			.deliver(
				&ctx.request_id,
				AuthenticationOutcome::Authenticated(AuthenticationResult {
					sub: session.sub().clone(),
					auth_time: session.auth_time(),
					acr: session.acr(),
					sid: session.sid().clone(),
				}),
			)
			.await?;
		Ok(Completed {
			session_cookie: cookie,
			slot: session.slot(),
			// The step-up is not an authentication with credentials: the known
			// browser is not renewed (doubt of T-03b, FR-074, BR-029).
			new_browser: false,
			remember: session.remember(),
		})
	}

	/// Best effort: forgets a pending login that can no longer be completed.
	async fn discard(&self, hash: &crate::authentication::domain::PendingLoginHash) {
		if let Ok(mut tx) = self.base.unit_of_work.begin().await
			&& tx.pending_logins().delete(hash).await.is_ok()
		{
			let _ = tx.commit().await;
		}
	}

	// --- email codes ---

	/// FR-030, FR-031, FR-032, FR-039: see [`EmailCodes::issue_and_send`]. If
	/// the provider does not accept the code the other factors are offered.
	async fn issue_and_send(
		&self,
		account: &AccountSummary,
		purpose: CodePurpose,
		others: Vec<FactorKind>,
	) -> Result<CodeSent, StepError> {
		match self
			.codes
			.issue_and_send(&account.sub, &account.email, purpose)
			.await
		{
			Ok(expires_at) => Ok(CodeSent { expires_at }),
			Err(IssueError::Limited {
				retry_at,
				retry_after_secs,
			}) => Err(StepError::SendLimited {
				retry_at,
				retry_after_secs,
			}),
			Err(IssueError::NotSent) => Err(StepError::CodeNotSent { factors: others }),
			Err(IssueError::Unavailable) => Err(StepError::Unavailable),
		}
	}

	/// FR-033, FR-034: see [`EmailCodes::check`].
	async fn check_email_code(
		&self,
		sub: &Subject,
		purpose: CodePurpose,
		presented: &SecretText,
	) -> Result<CodeVerdict, StepError> {
		self.codes
			.check(sub, purpose, presented)
			.await
			.map_err(|_| StepError::Unavailable)
	}
}
