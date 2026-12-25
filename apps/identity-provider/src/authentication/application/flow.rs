//! Shared dependencies and helpers of the login flow use cases.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use super::audit_trail::{fact_event, notice_literal, record_best_effort};
use super::ports::{
	AccountDirectory, AuthorizationResultSink, Clock, LockoutQueries, PasswordVerifier,
	PendingAuthorizationRequest, PendingRequest, PendingRequestId, SecurityNotice, SessionQueries,
	UnitOfWork,
};
use super::security_notices::{NoticeDelivery, SecurityNotices};
use super::session_issue::{Presented, reattach_presented};
use crate::authentication::domain::{
	AuditKind, BrowserIdHash, EmailAddress, RequestContext, SlotCookie, Subject,
};

/// A dependency that does not answer in 2 seconds is considered down
/// (BR-029, FR-089, FR-090).
pub const DEPENDENCY_TIMEOUT: Duration = Duration::from_secs(2);

/// The request cannot be served: the user gets the error page (FR-002,
/// FR-089, FR-090).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
	/// The pending request does not exist or expired (FR-002).
	NotFound,
	/// A dependency or the storage failed: fail closed (BR-017).
	Unavailable,
}

/// Whom a fact is about, for the audit event of a failed notice (FR-076,
/// FR-086): the `sub` if known, the `client_id` of the request if there is one
/// and the context of the request.
#[derive(Clone, Copy)]
pub(super) struct Who<'a> {
	pub sub: Option<&'a Subject>,
	pub client_id: Option<&'a str>,
	pub context: &'a RequestContext,
}

/// Everything the login flow needs, shared by its use cases. Cloning is cheap.
#[derive(Clone)]
pub struct LoginFlow {
	pub(super) unit_of_work: Arc<dyn UnitOfWork>,
	pub(super) sessions: Arc<dyn SessionQueries>,
	pub(super) lockout: Arc<dyn LockoutQueries>,
	pub(super) pending: Arc<dyn PendingAuthorizationRequest>,
	pub(super) results: Arc<dyn AuthorizationResultSink>,
	pub(super) passwords: Arc<dyn PasswordVerifier>,
	pub(super) directory: Arc<dyn AccountDirectory>,
	pub(super) clock: Arc<dyn Clock>,
	pub(super) timeout: Duration,
	/// Security notices by email (US-011). Without them the flow sends none.
	pub(super) notices: Option<SecurityNotices>,
}

/// Ports of the flow. Built by the wiring from the context adapters.
pub struct LoginFlowPorts {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	pub sessions: Arc<dyn SessionQueries>,
	pub lockout: Arc<dyn LockoutQueries>,
	pub pending: Arc<dyn PendingAuthorizationRequest>,
	pub results: Arc<dyn AuthorizationResultSink>,
	pub passwords: Arc<dyn PasswordVerifier>,
	pub directory: Arc<dyn AccountDirectory>,
	pub clock: Arc<dyn Clock>,
}

impl LoginFlow {
	pub fn new(ports: LoginFlowPorts) -> Self {
		Self {
			unit_of_work: ports.unit_of_work,
			sessions: ports.sessions,
			lockout: ports.lockout,
			pending: ports.pending,
			results: ports.results,
			passwords: ports.passwords,
			directory: ports.directory,
			clock: ports.clock,
			timeout: DEPENDENCY_TIMEOUT,
			notices: None,
		}
	}

	/// Turns on the security notices of US-011 (new browser, lockout, factor
	/// enrolled). A notice that cannot be sent never breaks the flow (FR-076).
	pub fn with_notices(mut self, notices: SecurityNotices) -> Self {
		self.notices = Some(notices);
		self
	}

	/// Another dependency timeout (tests use a short one).
	pub fn with_dependency_timeout(mut self, timeout: Duration) -> Self {
		self.timeout = timeout;
		self
	}

	/// Awaits a dependency for at most the dependency timeout.
	pub(super) async fn bounded<T>(&self, call: impl Future<Output = T>) -> Option<T> {
		tokio::time::timeout(self.timeout, call).await.ok()
	}

	/// Where the browser goes back to once the outcome of `id` was handed
	/// over (BR-019).
	pub fn return_location(&self, id: &PendingRequestId) -> String {
		self.results.return_location(id)
	}

	/// FR-001, FR-002, FR-090: reads the pending request.
	pub(super) async fn load_request(
		&self,
		id: &PendingRequestId,
	) -> Result<PendingRequest, RequestError> {
		match self.bounded(self.pending.find(id)).await {
			Some(Ok(Some(request))) => Ok(request),
			Some(Ok(None)) => Err(RequestError::NotFound),
			Some(Err(_)) | None => Err(RequestError::Unavailable),
		}
	}

	/// The slot cookies of a request and the browsers of the valid sessions
	/// they open (decision 17): the session issue takes those locks first.
	pub(super) async fn presented(
		&self,
		cookies: &[SlotCookie],
	) -> Result<Presented, RequestError> {
		if cookies.is_empty() {
			return Ok(Presented::none());
		}
		let sessions = self
			.sessions
			.valid_sessions_of_cookies(cookies, self.clock.now())
			.await
			.map_err(|_| RequestError::Unavailable)?;
		let browsers = sessions
			.into_iter()
			.map(|session| session.browser)
			.collect();
		Ok(Presented::new(cookies.to_vec(), browsers))
	}

	/// FR-110: the service assigned `browser` to a request that presents
	/// `cookies`, so the valid sessions they open move to it, in one
	/// transaction. Call it whenever an identifier is assigned and no session
	/// is issued in the same request. If it fails the caller must not hand the
	/// identifier to the browser, so the next request assigns again.
	pub async fn adopt_sessions(
		&self,
		browser: &BrowserIdHash,
		cookies: &[SlotCookie],
	) -> Result<(), RequestError> {
		let presented = self.presented(cookies).await?;
		if !presented.opens_any() {
			return Ok(());
		}
		let now = self.clock.now();
		let unavailable = |_| RequestError::Unavailable;
		let mut tx = self.unit_of_work.begin().await.map_err(unavailable)?;
		reattach_presented(tx.as_mut(), browser, &presented, now)
			.await
			.map_err(unavailable)?;
		tx.commit().await.map_err(unavailable)
	}

	/// FR-073: the account authenticated with credentials from a browser it
	/// had not used in the last 90 days. Fail open: whatever happens to the
	/// lookup of the address or to the send, the flow goes on (FR-076); a send
	/// that fails is audited.
	pub(super) async fn notify_new_browser(&self, sub: &Subject, who: Who<'_>) {
		let Some(notices) = &self.notices else {
			return;
		};
		if let Ok(Some(email)) = self.email_of(sub).await
			&& notices.send(&email, SecurityNotice::NewBrowser).await == NoticeDelivery::Failed
		{
			self.audit_failed_notice(SecurityNotice::NewBrowser, who)
				.await;
		}
	}

	/// FR-072: a failure just blocked the pair of `identifier`.
	pub(super) async fn notify_lockout(&self, identifier: &str, who: Who<'_>) {
		if let Some(notices) = &self.notices
			&& notices.lockout_of(identifier).await == Some(NoticeDelivery::Failed)
		{
			self.audit_failed_notice(SecurityNotice::Lockout, who).await;
		}
	}

	/// FR-075, FR-076: a notice to a known address, fail open; a send that
	/// fails is audited.
	pub(super) async fn notify(&self, email: &EmailAddress, notice: SecurityNotice, who: Who<'_>) {
		if let Some(notices) = &self.notices
			&& notices.send(email, notice).await == NoticeDelivery::Failed
		{
			self.audit_failed_notice(notice, who).await;
		}
	}

	/// FR-076, FR-085: the failure of a security notice goes to the audit
	/// trail (local only). It never breaks the flow: if it cannot be audited
	/// either, only a line without data is left in the operation log.
	async fn audit_failed_notice(&self, notice: SecurityNotice, who: Who<'_>) {
		record_best_effort(
			&self.unit_of_work,
			fact_event(
				AuditKind::NoticeFailed,
				who.sub,
				who.client_id,
				Some(notice_literal(notice)),
				who.context,
				self.clock.now(),
			),
		)
		.await;
	}

	/// Email of an account for a prefilled login (FR-016); `None` if the
	/// account is unknown or the directory answered nothing useful.
	pub(super) async fn email_of(
		&self,
		sub: &crate::authentication::domain::Subject,
	) -> Result<Option<EmailAddress>, RequestError> {
		match self.bounded(self.directory.find(sub)).await {
			Some(Ok(found)) => Ok(found.map(|account| account.email)),
			Some(Err(_)) | None => Err(RequestError::Unavailable),
		}
	}
}
