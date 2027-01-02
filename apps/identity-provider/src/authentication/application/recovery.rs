//! Password recovery (US-009: FR-032, FR-059 to FR-069, FR-091, BR-008,
//! BR-010, BR-012, BR-013, BR-027, BR-028, BR-029) and the notice of the change
//! (FR-075).
//!
//! Steps, each its own use case:
//!
//! 1. [`RecoveryFlow::request_code`]: the user sends an identifier. The answer
//!    is the same whether the account exists, is active or has reached the send
//!    limit; a code goes out only if it exists and is `Active` (FR-059,
//!    decision 18). Nothing in the answer depends on the account (FR-032).
//! 2. [`RecoveryFlow::verify_code`]: identifier and code. Wrong codes, unknown
//!    identifiers and accounts that cannot recover fail alike and count for the
//!    (identifier, IP) pair (FR-070). A right code opens a **recovery in
//!    progress** (an opaque handle, bound to the request and the browser) at the
//!    second factor, if the account has one (FR-060), or at the new password.
//! 3. The second factor, if any: [`RecoveryFlow::options`],
//!    [`RecoveryFlow::send_second_factor_code`] (a new code for the purpose
//!    `second_factor`, never the recovery code, FR-091, BR-027) and
//!    [`RecoveryFlow::verify_second_factor`].
//! 4. [`RecoveryFlow::set_password`]: the leaked-password probe runs first
//!    (FR-063, FR-064, FR-065), then `identity-and-accounts` validates, hashes
//!    and keeps the password (FR-066, BR-001). The sessions of the account are
//!    closed with the cause `password_recovery` and a new one opens with the
//!    `acr` of the verified factors (FR-067, FR-068); the result goes back to
//!    `authorization` if the pending request is still there, and if it is not
//!    the session stays and the user is told the password changed (FR-069).
//!
//! The pending request is required only at the first step: it may expire while
//! the user recovers and the flow still ends (FR-069).
//!
//! # The leaked-password check, in order
//!
//! The probe (the API, with the 2 s limit of FR-065) runs **before** the
//! password reaches `identity-and-accounts`. If it says the password is
//! leaked the change stops there. If it says not leaked, or does not answer,
//! `SetPassword` runs and checks the policy and the **local list** (always:
//! that is the fallback of FR-065, and also a second check when the API did
//! answer). So the local list is consulted for every password that the API
//! does not reject.

use std::sync::Arc;

use tracing::Instrument;

use super::audit_trail::{closing_event, fact_event, record};
use super::deliveries::EmailDeliveries;
use super::email_codes::{EmailCodes, IssueError};
use super::flow::{LoginFlow, RequestError, Who};
use super::lockout::record_failure;
use super::password_login::OpenSession;
use super::ports::{
	AccountStanding, AccountSummary, AuthenticationOutcome, AuthenticationResult, CodeHasher,
	CodeVerdict, EmailSender, FactorKind, FactorsError, LeakedPasswordProbe, PasswordChange,
	PasswordPolicyRule, PasswordSetter, PendingRequestId, RecoveryDirectory, RecoveryLookup,
	SecondFactorGateway, SecurityNotice,
};
use super::second_factor::{CodeSent, FactorOptions, SecondFactorKind};
use super::session_issue::{IssueSession, Issued, check_capacity, issue_session};
use crate::authentication::domain::{
	Acr, AttemptKey, AuditKind, BrowserIdHash, CloseCause, CodePurpose, LockoutPolicy, NewRecovery,
	PasswordRecovery, RecoveryHandle, RecoveryHash, RecoveryStage, RequestContext, SecretText,
	SessionCookie, SessionId, SessionSlot, SlotCookie, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// How many times closing the sessions of the account is tried once the
/// password changed: it is the point of the whole recovery (BR-013).
const CLOSE_ATTEMPTS: usize = 2;

/// Everything the recovery needs besides the login flow.
pub struct RecoveryPorts {
	pub base: LoginFlow,
	pub gateway: Arc<dyn SecondFactorGateway>,
	pub directory: Arc<dyn RecoveryDirectory>,
	pub setter: Arc<dyn PasswordSetter>,
	pub probe: Arc<dyn LeakedPasswordProbe>,
	pub mailer: Arc<dyn EmailSender>,
	pub hasher: Arc<dyn CodeHasher>,
}

/// Use cases of US-009. Cloning it is cheap.
#[derive(Clone)]
pub struct RecoveryFlow {
	base: LoginFlow,
	gateway: Arc<dyn SecondFactorGateway>,
	directory: Arc<dyn RecoveryDirectory>,
	setter: Arc<dyn PasswordSetter>,
	probe: Arc<dyn LeakedPasswordProbe>,
	codes: EmailCodes,
	deliveries: EmailDeliveries,
}

/// The user asks for a recovery code (FR-059).
#[derive(Debug, Clone)]
pub struct RecoveryRequest {
	pub request_id: PendingRequestId,
	/// As typed.
	pub identifier: String,
	pub context: RequestContext,
}

/// The user sends the recovery code (FR-059).
#[derive(Debug, Clone)]
pub struct CodeCommand {
	pub request_id: PendingRequestId,
	/// As typed.
	pub identifier: String,
	pub code: SecretText,
	/// Groups the sessions of the browser (BR-007); it never authenticates.
	pub browser: BrowserIdHash,
	/// The IP is required: failures count per pair.
	pub context: RequestContext,
}

/// Where the recovery goes after the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryStep {
	/// The account has a second factor: ask for it (FR-060).
	SecondFactor,
	/// The user is verified: ask for the new password (FR-061).
	NewPassword,
}

/// A right recovery code: the handle (a cookie) and the next step.
#[derive(Debug)]
pub struct RecoveryStarted {
	pub handle: RecoveryHandle,
	pub next: RecoveryStep,
}

/// Who asks in the steps after the code: the request, the handle, the browser
/// and the origin. The handle alone opens nothing.
#[derive(Debug, Clone)]
pub struct RecoveryContext {
	pub request_id: PendingRequestId,
	pub handle: RecoveryHandle,
	pub browser: BrowserIdHash,
	/// The session cookies the request presents: their slots are taken even if
	/// the browser cookie is missing or new (decision 17).
	pub session_cookies: Vec<SlotCookie>,
	/// IP and user agent. The IP is required: failures count per pair.
	pub context: RequestContext,
}

/// The factors the user can use to verify (FR-029).
pub type RecoveryOptions = FactorOptions;

/// The new password (FR-061).
#[derive(Debug, Clone)]
pub struct PasswordCommand {
	pub password: SecretText,
	/// The session the user chose to close because the browser holds 5
	/// (FR-050).
	pub close_session: Option<SessionId>,
}

/// The session opened after the recovery (FR-068).
#[derive(Debug)]
pub struct RecoverySession {
	pub cookie: SessionCookie,
	pub slot: SessionSlot,
}

/// How the flow goes on once the password changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryContinuation {
	/// The result went back to `authorization` (FR-068).
	ReturnToAuthorization,
	/// The pending request is gone or `authorization` cannot be reached: the
	/// user is told the password changed and invited back to the application
	/// (FR-069).
	PasswordChanged,
}

#[derive(Debug)]
pub struct Recovered {
	/// `None` if the new session could not be opened (the password did change
	/// and the old sessions are closed: the user signs in again).
	pub session: Option<RecoverySession>,
	pub continuation: RecoveryContinuation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryError {
	/// The pending request does not exist or expired (first step only).
	RequestNotFound,
	/// The recovery is missing, expired, of another request or browser or at
	/// another step: it starts again.
	RecoveryInvalid,
	/// The pair is blocked: no code was checked (FR-071).
	Blocked { remaining_secs: u64 },
	/// The code is wrong, expired, used or for an account that cannot recover:
	/// one reason for all (FR-033, FR-034, FR-059).
	InvalidCode,
	/// The account is not active any more.
	AccountDisabled,
	/// The email provider did not accept the second-factor code (FR-039).
	CodeNotSent { factors: Vec<FactorKind> },
	/// 3 sends in 15 minutes (FR-032), told only once the account is verified.
	SendLimited {
		retry_at: crate::shared_kernel::Timestamp,
		retry_after_secs: u64,
	},
	/// The account has not enrolled that factor.
	FactorNotAvailable,
	/// The password breaks the policy: every broken rule (FR-062).
	PolicyViolation(Vec<PasswordPolicyRule>),
	/// The password is a leaked one (FR-063).
	LeakedPassword,
	/// The browser holds 5 valid sessions of other accounts (FR-050). Nothing
	/// was changed.
	SessionLimitReached { sessions: Vec<OpenSession> },
	/// Without the client IP the limit cannot be applied: fail closed.
	SourceIpUnknown,
	/// A dependency or the storage failed (FR-089, BR-017): error page.
	Unavailable,
}

impl From<RequestError> for RecoveryError {
	fn from(error: RequestError) -> Self {
		match error {
			RequestError::NotFound => Self::RequestNotFound,
			RequestError::Unavailable => Self::Unavailable,
		}
	}
}

fn storage(_: DomainError) -> RecoveryError {
	RecoveryError::Unavailable
}

/// A recovery in progress that passed every check of one step.
struct Loaded {
	recovery: PasswordRecovery,
	account: AccountSummary,
}

impl RecoveryFlow {
	pub fn new(ports: RecoveryPorts) -> Self {
		let codes = EmailCodes::new(&ports.base, ports.mailer, ports.hasher);
		Self {
			base: ports.base,
			gateway: ports.gateway,
			directory: ports.directory,
			setter: ports.setter,
			probe: ports.probe,
			codes,
			deliveries: EmailDeliveries::default(),
		}
	}

	/// Shares the deliveries with whoever waits for them at shutdown.
	pub fn with_deliveries(mut self, deliveries: EmailDeliveries) -> Self {
		self.deliveries = deliveries;
		self
	}

	/// Waits for the emails that went out after their answer.
	pub async fn finish_deliveries(&self) {
		self.deliveries.finish().await;
	}

	// --- step 1: the code ---

	/// FR-059, FR-032: sends a recovery code if the account exists and is
	/// active. Whatever the case, the answer is `Ok(())` (the same message);
	/// only a failure of a dependency (BR-017) or an unknown request is told.
	pub async fn request_code(&self, request: RecoveryRequest) -> Result<(), RecoveryError> {
		self.base.load_request(&request.request_id).await?;
		let account = match self.lookup(&request.identifier).await {
			RecoveryLookup::Unavailable => return Err(RecoveryError::Unavailable),
			RecoveryLookup::NotRecoverable => None,
			RecoveryLookup::Recoverable { sub } => self.active_account(&sub).await?,
		};
		let Some(account) = account else {
			// Pay what a real send costs so the answer takes the same shape.
			self.codes.spend_issue_cost().await;
			return Ok(());
		};
		match self.codes.issue(&account.sub, CodePurpose::Recovery).await {
			// FR-059: the answer does not wait for the provider, and a code it
			// refuses is discarded without telling.
			Ok(issued) => {
				let codes = self.codes.clone();
				self.deliveries.start(
					async move {
						let _ = codes.deliver(&issued, &account.email).await;
					}
					// Its logs are still those of the request.
					.in_current_span(),
				);
				Ok(())
			}
			// FR-032: the limit is not revealed.
			Err(IssueError::Limited { .. }) => {
				self.codes.spend_issue_cost().await;
				Ok(())
			}
			Err(IssueError::NotSent | IssueError::Unavailable) => Err(RecoveryError::Unavailable),
		}
	}

	/// FR-059, FR-060, FR-070, FR-071: checks the code and opens the recovery.
	pub async fn verify_code(
		&self,
		command: CodeCommand,
	) -> Result<RecoveryStarted, RecoveryError> {
		let ip = command.context.ip().ok_or(RecoveryError::SourceIpUnknown)?;
		let key = AttemptKey::of(&command.identifier, ip);
		self.reject_if_blocked(&key).await?;

		let account = if command.identifier.trim().is_empty() || command.code.expose().is_empty() {
			None
		} else {
			match self.lookup(&command.identifier).await {
				RecoveryLookup::Unavailable => return Err(RecoveryError::Unavailable),
				RecoveryLookup::NotRecoverable => None,
				RecoveryLookup::Recoverable { sub } => self.active_account(&sub).await?,
			}
		};
		let Some(account) = account else {
			self.codes.spend_issue_cost().await;
			self.fail(&key, None, AuditKind::EmailCodeRejected, &command.context)
				.await?;
			return Err(RecoveryError::InvalidCode);
		};
		// Read before the code is spent: if it fails the code stays usable.
		let factors = self.enrolled(&account.sub).await?;
		let verdict = self
			.codes
			.check(&account.sub, CodePurpose::Recovery, &command.code)
			.await
			.map_err(|_| RecoveryError::Unavailable)?;
		if verdict == CodeVerdict::Rejected {
			self.fail(
				&key,
				Some(&account),
				AuditKind::EmailCodeRejected,
				&command.context,
			)
			.await?;
			return Err(RecoveryError::InvalidCode);
		}

		let handle = RecoveryHandle::generate().map_err(|_| RecoveryError::Unavailable)?;
		let next = if factors.is_empty() {
			RecoveryStep::NewPassword
		} else {
			RecoveryStep::SecondFactor
		};
		let stage = match next {
			RecoveryStep::SecondFactor => RecoveryStage::SecondFactor,
			RecoveryStep::NewPassword => RecoveryStage::NewPassword,
		};
		let now = self.base.clock.now();
		let recovery = PasswordRecovery::begin(
			NewRecovery {
				hash: handle.hash(),
				request_id: command.request_id.as_str().to_owned(),
				sub: account.sub.clone(),
				identifier: key.identifier().clone(),
				browser: command.browser,
				stage,
				second_factor_verified: false,
			},
			now,
		);
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		tx.recoveries().save(&recovery).await.map_err(storage)?;
		tx.commit().await.map_err(storage)?;
		Ok(RecoveryStarted { handle, next })
	}

	// --- step 3: the second factor ---

	/// FR-029, FR-060: the factors the user can use.
	pub async fn options(&self, ctx: &RecoveryContext) -> Result<RecoveryOptions, RecoveryError> {
		let loaded = self.load(ctx, RecoveryStage::SecondFactor).await?;
		let factors = self.enrolled(loaded.recovery.sub()).await?;
		Ok(FactorOptions {
			backup_code: !factors.is_empty(),
			factors,
		})
	}

	/// FR-091, BR-027: a new code for the second factor, distinct from the
	/// recovery code (that one was used up when it was accepted).
	pub async fn send_second_factor_code(
		&self,
		ctx: &RecoveryContext,
	) -> Result<CodeSent, RecoveryError> {
		let loaded = self.load(ctx, RecoveryStage::SecondFactor).await?;
		let sub = loaded.recovery.sub().clone();
		let enrolled = self.enrolled(&sub).await?;
		if !enrolled.contains(&FactorKind::Email) {
			return Err(RecoveryError::FactorNotAvailable);
		}
		let others: Vec<FactorKind> = enrolled
			.into_iter()
			.filter(|kind| *kind != FactorKind::Email)
			.collect();
		match self
			.codes
			.issue_and_send(&sub, &loaded.account.email, CodePurpose::SecondFactor)
			.await
		{
			Ok(expires_at) => Ok(CodeSent { expires_at }),
			Err(IssueError::Limited {
				retry_at,
				retry_after_secs,
			}) => Err(RecoveryError::SendLimited {
				retry_at,
				retry_after_secs,
			}),
			Err(IssueError::NotSent) => Err(RecoveryError::CodeNotSent { factors: others }),
			Err(IssueError::Unavailable) => Err(RecoveryError::Unavailable),
		}
	}

	/// FR-060: verifies the second factor; the password comes next.
	pub async fn verify_second_factor(
		&self,
		ctx: &RecoveryContext,
		kind: SecondFactorKind,
		code: &SecretText,
	) -> Result<(), RecoveryError> {
		let loaded = self.load(ctx, RecoveryStage::SecondFactor).await?;
		let ip = ctx.context.ip().ok_or(RecoveryError::SourceIpUnknown)?;
		let key = AttemptKey::new(loaded.recovery.identifier().clone(), ip);
		self.reject_if_blocked(&key).await?;
		let sub = loaded.recovery.sub();
		let verdict = if code.expose().trim().is_empty() {
			CodeVerdict::Rejected
		} else {
			match kind {
				SecondFactorKind::Totp => {
					self.gateway_call(self.gateway.verify_totp(sub, code, &ctx.context))
						.await?
				}
				SecondFactorKind::BackupCode => {
					self.gateway_call(self.gateway.use_backup_code(sub, code, &ctx.context))
						.await?
				}
				SecondFactorKind::EmailCode => self
					.codes
					.check(sub, CodePurpose::SecondFactor, code)
					.await
					.map_err(|_| RecoveryError::Unavailable)?,
			}
		};
		if verdict == CodeVerdict::Rejected {
			let rejected = match kind {
				SecondFactorKind::Totp => AuditKind::TotpRejected,
				SecondFactorKind::BackupCode => AuditKind::BackupCodeRejected,
				SecondFactorKind::EmailCode => AuditKind::EmailCodeRejected,
			};
			self.fail(&key, Some(&loaded.account), rejected, &ctx.context)
				.await?;
			return Err(RecoveryError::InvalidCode);
		}
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		let mut recovery = tx
			.recoveries()
			.find(loaded.recovery.hash())
			.await
			.map_err(storage)?
			.ok_or(RecoveryError::RecoveryInvalid)?;
		recovery
			.second_factor_verified()
			.map_err(|_| RecoveryError::RecoveryInvalid)?;
		tx.recoveries().save(&recovery).await.map_err(storage)?;
		tx.commit().await.map_err(storage)?;
		Ok(())
	}

	// --- step 4: the new password ---

	/// FR-061 to FR-069, FR-075: sets the new password, closes the sessions and
	/// opens a new one.
	pub async fn set_password(
		&self,
		ctx: &RecoveryContext,
		command: PasswordCommand,
	) -> Result<Recovered, RecoveryError> {
		let loaded = self.load(ctx, RecoveryStage::NewPassword).await?;
		let sub = loaded.recovery.sub().clone();

		// FR-063 to FR-065: the API first. A leaked password stops here; no
		// answer (error, timeout, unreadable) leaves the local list of
		// `identity-and-accounts` as the check (it always runs, see the module
		// documentation).
		if let Some(Ok(true)) = self
			.base
			.bounded(self.probe.is_leaked(&command.password))
			.await
		{
			return Err(RecoveryError::LeakedPassword);
		}

		// FR-050: the browser must have room for the new session. Nothing is
		// changed if it has not.
		{
			let presented = self.base.presented(&ctx.session_cookies).await?;
			let now = self.base.clock.now();
			let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
			let full = check_capacity(
				tx.as_mut(),
				&sub,
				&ctx.browser,
				&presented,
				command.close_session.as_ref(),
				now,
			)
			.await
			.map_err(storage)?;
			drop(tx);
			if let Some(views) = full {
				let sessions = self
					.base
					.describe(views)
					.await
					.map_err(|_| RecoveryError::Unavailable)?;
				return Err(RecoveryError::SessionLimitReached { sessions });
			}
		}

		// Nobody else may set a password with this handle meanwhile.
		self.claim(loaded.recovery.hash()).await?;
		let change = self
			.base
			.bounded(self.setter.set(&sub, &command.password, &ctx.context))
			.await;
		match change {
			Some(PasswordChange::Changed) => {}
			// Not answered in time: the password may have changed, so the
			// handle stays claimed (fail closed) until it expires.
			None => return Err(RecoveryError::Unavailable),
			Some(refused) => {
				self.release(loaded.recovery.hash()).await;
				return Err(match refused {
					PasswordChange::PolicyViolation(rules) => RecoveryError::PolicyViolation(rules),
					PasswordChange::LeakedPassword => RecoveryError::LeakedPassword,
					PasswordChange::AccountNotEligible => RecoveryError::AccountDisabled,
					PasswordChange::Changed | PasswordChange::Unavailable => {
						RecoveryError::Unavailable
					}
				});
			}
		}

		// FR-067: the password is the user's now; every session of the account
		// goes, then the handle is consumed.
		// FR-086: the `client_id` of the request, if it is still there. Best
		// effort: without an answer the events carry none.
		let client_id = self.client_of(&ctx.request_id).await;
		self.close_sessions(
			&sub,
			loaded.recovery.hash(),
			client_id.as_deref(),
			&ctx.context,
		)
		.await?;
		let recovered = self
			.open_session(ctx, &loaded, command.close_session, client_id.clone())
			.await;
		// FR-075: the account is told, fail open.
		self.base
			.notify(
				&loaded.account.email,
				SecurityNotice::PasswordChanged,
				Who {
					sub: Some(&sub),
					client_id: client_id.as_deref(),
					context: &ctx.context,
				},
			)
			.await;
		Ok(recovered)
	}

	// --- shared steps ---

	async fn lookup(&self, identifier: &str) -> RecoveryLookup {
		if identifier.trim().is_empty() {
			return RecoveryLookup::NotRecoverable;
		}
		self.base
			.bounded(self.directory.find(identifier))
			.await
			.unwrap_or(RecoveryLookup::Unavailable)
	}

	/// The account if it is active; `None` if it is not (it cannot recover).
	async fn active_account(&self, sub: &Subject) -> Result<Option<AccountSummary>, RecoveryError> {
		match self.base.bounded(self.base.directory.find(sub)).await {
			Some(Ok(Some(account))) if account.standing == AccountStanding::Active => {
				Ok(Some(account))
			}
			Some(Ok(_)) => Ok(None),
			Some(Err(_)) | None => Err(RecoveryError::Unavailable),
		}
	}

	async fn enrolled(&self, sub: &Subject) -> Result<Vec<FactorKind>, RecoveryError> {
		self.gateway_call(self.gateway.enrolled(sub)).await
	}

	/// A call to `identity-and-accounts` that does not answer in 2 seconds is
	/// down (BR-029, FR-089).
	async fn gateway_call<T>(
		&self,
		call: impl std::future::Future<Output = Result<T, FactorsError>>,
	) -> Result<T, RecoveryError> {
		match self.base.bounded(call).await {
			Some(Ok(value)) => Ok(value),
			Some(Err(FactorsError::AccountNotActive)) => Err(RecoveryError::AccountDisabled),
			Some(Err(_)) | None => Err(RecoveryError::Unavailable),
		}
	}

	/// FR-071: a blocked pair is rejected without checking any code.
	async fn reject_if_blocked(&self, key: &AttemptKey) -> Result<(), RecoveryError> {
		let now = self.base.clock.now();
		let blocked = self
			.base
			.lockout
			.blocked_until(key, now)
			.await
			.map_err(storage)?;
		match blocked {
			Some(until) => Err(RecoveryError::Blocked {
				remaining_secs: LockoutPolicy::remaining_secs(until, now),
			}),
			None => Ok(()),
		}
	}

	/// FR-070: a rejected code is a failure of the pair, audited in the same
	/// transaction as its counter; the one that blocks it tells the account, if
	/// there is one (FR-072). The event carries no `client_id`: the step has not
	/// read the pending request (doubt of T-07a).
	async fn fail(
		&self,
		key: &AttemptKey,
		account: Option<&AccountSummary>,
		rejected: AuditKind,
		context: &RequestContext,
	) -> Result<(), RecoveryError> {
		let now = self.base.clock.now();
		let rejection = fact_event(
			rejected,
			account.map(|account| &account.sub),
			None,
			Some("recovery"),
			context,
			now,
		);
		let blocked = record_failure(self.base.unit_of_work.as_ref(), key, now, rejection)
			.await
			.map_err(storage)?;
		if let (Some(_), Some(account)) = (blocked, account) {
			self.base
				.notify(
					&account.email,
					SecurityNotice::Lockout,
					Who {
						sub: Some(&account.sub),
						client_id: None,
						context,
					},
				)
				.await;
		}
		Ok(())
	}

	/// The `client_id` of the pending request, if `authorization` still has it
	/// and answers in time.
	async fn client_of(&self, request: &PendingRequestId) -> Option<String> {
		match self.base.bounded(self.base.pending.find(request)).await {
			Some(Ok(Some(found))) => found.client_id,
			_ => None,
		}
	}

	/// The recovery exists, the handle opens a live one of this request and
	/// browser at this stage, and the account is active.
	async fn load(
		&self,
		ctx: &RecoveryContext,
		stage: RecoveryStage,
	) -> Result<Loaded, RecoveryError> {
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		let found = tx
			.recoveries()
			.find(&ctx.handle.hash())
			.await
			.map_err(storage)?;
		drop(tx);
		let recovery = found
			.filter(|recovery| {
				recovery.is_valid_at(now)
					&& recovery.belongs_to(ctx.request_id.as_str(), &ctx.browser)
					&& recovery.stage() == stage
			})
			.ok_or(RecoveryError::RecoveryInvalid)?;
		let account = match self
			.base
			.bounded(self.base.directory.find(recovery.sub()))
			.await
		{
			Some(Ok(Some(account))) => account,
			Some(Ok(None)) => return Err(RecoveryError::RecoveryInvalid),
			Some(Err(_)) | None => return Err(RecoveryError::Unavailable),
		};
		if account.standing != AccountStanding::Active {
			return Err(RecoveryError::AccountDisabled);
		}
		// Another recovery or the owner changed the password meanwhile.
		if account.password_changed_since(recovery.created_at()) {
			return Err(RecoveryError::RecoveryInvalid);
		}
		Ok(Loaded { recovery, account })
	}

	/// Marks the recovery as being applied; fails if another request got there
	/// first (or the recovery is gone).
	async fn claim(&self, hash: &RecoveryHash) -> Result<(), RecoveryError> {
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await.map_err(storage)?;
		let mut recovery = tx
			.recoveries()
			.find(hash)
			.await
			.map_err(storage)?
			.filter(|recovery| recovery.is_valid_at(now))
			.ok_or(RecoveryError::RecoveryInvalid)?;
		recovery
			.start_applying()
			.map_err(|_| RecoveryError::RecoveryInvalid)?;
		tx.recoveries().save(&recovery).await.map_err(storage)?;
		tx.commit().await.map_err(storage)?;
		Ok(())
	}

	/// Best effort: the password was refused, so the user may try another.
	async fn release(&self, hash: &RecoveryHash) {
		let Ok(mut tx) = self.base.unit_of_work.begin().await else {
			return;
		};
		if let Ok(Some(mut recovery)) = tx.recoveries().find(hash).await
			&& recovery.stop_applying().is_ok()
			&& tx.recoveries().save(&recovery).await.is_ok()
		{
			let _ = tx.commit().await;
		}
	}

	/// FR-067, BR-013: closes every open session of the account with the cause
	/// `password_recovery` and consumes the handle. The browsers are locked in
	/// a fixed order first (like the session issue does) so this cannot
	/// deadlock with a login. It is tried again once: the password is already
	/// the user's, and leaving the old sessions open would defeat the recovery.
	async fn close_sessions(
		&self,
		sub: &Subject,
		hash: &RecoveryHash,
		client_id: Option<&str>,
		context: &RequestContext,
	) -> Result<(), RecoveryError> {
		let mut last = RecoveryError::Unavailable;
		for _ in 0..CLOSE_ATTEMPTS {
			match self.try_close_sessions(sub, hash, client_id, context).await {
				Ok(()) => return Ok(()),
				Err(error) => last = storage(error),
			}
		}
		Err(last)
	}

	async fn try_close_sessions(
		&self,
		sub: &Subject,
		hash: &RecoveryHash,
		client_id: Option<&str>,
		context: &RequestContext,
	) -> Result<(), DomainError> {
		let now = self.base.clock.now();
		let mut tx = self.base.unit_of_work.begin().await?;
		// Before reading the sessions: see `try_close_sessions_of_account`.
		tx.pending_logins().delete_of_account(sub, None).await?;
		let known = tx.sessions().open_of_subject(sub).await?;
		let mut browsers: Vec<BrowserIdHash> = Vec::new();
		for session in &known {
			if !browsers.iter().any(|b| b.matches(session.browser())) {
				browsers.push(session.browser().clone());
			}
		}
		browsers.sort_by(|a, b| a.as_str().cmp(b.as_str()));
		for browser in &browsers {
			tx.sessions().lock_browser(browser).await?;
		}
		// Read again under the locks: a login may have slipped in.
		for mut session in tx.sessions().open_of_subject(sub).await? {
			session
				.close(CloseCause::PasswordRecovery, now)
				.map_err(|_| DomainError::unavailable("the stored session is inconsistent"))?;
			tx.sessions().save(&session).await?;
			record(
				tx.as_mut(),
				closing_event(&session, CloseCause::PasswordRecovery, context, now),
			)
			.await?;
		}
		tx.recoveries().delete(hash).await?;
		// FR-085, FR-106: the password change, written with the consumption of
		// the handle and the closing of the sessions (the password itself is
		// stored by `identity-and-accounts`, which audits its own event).
		record(
			tx.as_mut(),
			password_changed_event(sub, client_id, context, now),
		)
		.await?;
		tx.commit().await
	}

	/// FR-068, FR-069: opens the session of the recovery and hands the result
	/// to `authorization` if the request is still there. A failure here never
	/// undoes the change: the user simply signs in again.
	async fn open_session(
		&self,
		ctx: &RecoveryContext,
		loaded: &Loaded,
		close_session: Option<SessionId>,
		client_id: Option<String>,
	) -> Recovered {
		let acr = if loaded.recovery.has_verified_second_factor() {
			Acr::Mfa
		} else {
			Acr::Pwd
		};
		let issued = async {
			let presented = self
				.base
				.presented(&ctx.session_cookies)
				.await
				.map_err(|_| ())?;
			let now = self.base.clock.now();
			let mut tx = self.base.unit_of_work.begin().await.map_err(|_| ())?;
			let issued = issue_session(
				tx.as_mut(),
				IssueSession {
					sub: loaded.recovery.sub().clone(),
					acr,
					remember: false,
					browser: ctx.browser.clone(),
					// This step needs the browser cookie: none is assigned.
					browser_assigned: false,
					presented,
					context: ctx.context.clone(),
					close_session,
					client_id,
				},
				now,
			)
			.await
			.map_err(|_| ())?;
			match issued {
				Issued::Ready {
					session, cookie, ..
				} => {
					tx.commit().await.map_err(|_| ())?;
					self.base
						.keep_if_active(&session, None)
						.await
						.map_err(|_| ())?;
					Ok((session, cookie))
				}
				Issued::LimitReached(_) => Err(()),
			}
		}
		.await;
		let Ok((session, cookie)) = issued else {
			return Recovered {
				session: None,
				continuation: RecoveryContinuation::PasswordChanged,
			};
		};
		let delivered = self
			.base
			.deliver(
				&ctx.request_id,
				AuthenticationOutcome::Authenticated(AuthenticationResult {
					sub: session.sub().clone(),
					auth_time: session.auth_time(),
					acr: session.acr(),
					sid: session.sid().clone(),
				}),
			)
			.await;
		Recovered {
			continuation: match delivered {
				Ok(()) => RecoveryContinuation::ReturnToAuthorization,
				// FR-069: the request expired (or cannot be reached): no result.
				Err(_) => RecoveryContinuation::PasswordChanged,
			},
			session: Some(RecoverySession {
				cookie,
				slot: session.slot(),
			}),
		}
	}
}

/// The password of `sub` was changed by the recovery (FR-085).
fn password_changed_event(
	sub: &Subject,
	client_id: Option<&str>,
	context: &RequestContext,
	now: Timestamp,
) -> crate::authentication::domain::AuthnAuditEvent {
	fact_event(
		AuditKind::PasswordChanged,
		Some(sub),
		client_id,
		None,
		context,
		now,
	)
}
