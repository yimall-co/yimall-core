//! Audit event of the context (US-013, US-020: FR-085, FR-086, FR-106, BR-020,
//! BR-034, NFR-010).
//!
//! It is immutable: it is recorded and read, never modified or deleted, and it
//! is kept indefinitely. It carries only the type, the `sub` if known, the
//! `client_id` if there is a request, the `sid` if there is a session, the
//! cause, the IP, the user agent and the instant (FR-086). Never passwords,
//! codes, secrets, hashes, tokens or cookie values (NFR-007).
//!
//! # What is published
//!
//! FR-106 / BR-034 publish through the outbox the successful login, the
//! failure of credentials or of a factor, the lockout, the factor enrollment,
//! the generation of backup codes, the password change and the closing of a
//! session with its cause. Decision 3 of the feature document: the failures
//! that `identity-and-accounts` already publishes (`credentials_rejected` and
//! `totp_rejected`) stay **local** here, so the central copy never counts one
//! failure twice. The failures only this context sees (an email code or a
//! backup code that was refused) are published. The notice failure
//! (FR-076) and the query of the trail itself are local only.

use super::administrator::AdministratorId;
use super::request_context::{RequestContext, SourceIp, UserAgent};
use super::session_token::SessionId;
use super::subject::Subject;
use crate::shared_kernel::Timestamp;

/// What happened. The literals are provisional (decision 8: the SPEC fixes
/// none), `snake_case` noun + participle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditKind {
	/// An authentication with credentials completed: new session, session
	/// authenticated again in place, or second factor of a step-up (FR-085).
	LoginSucceeded,
	/// The pair (identifier, IP) was blocked (BR-011). Published.
	LoginBlocked,
	/// A password was refused (FR-085). **Local only** (decision 3).
	CredentialsRejected,
	/// A TOTP code was refused (FR-085). **Local only**: identity publishes
	/// `totp_rejected` (decision 3).
	TotpRejected,
	/// An email code was refused; only this context sees it. Published.
	EmailCodeRejected,
	/// A backup code was refused; identity does not publish it. Published.
	BackupCodeRejected,
	/// A second factor was enrolled during a login (FR-085). Published.
	FactorEnrolled,
	/// Backup codes were generated at the enrollment (FR-085). Published.
	BackupCodesIssued,
	/// The password was changed by the recovery (FR-085). Published.
	PasswordChanged,
	/// A session was closed, with its cause (FR-085). Published.
	SessionClosed,
	/// A security notice could not be sent (FR-076, FR-085). Local only.
	NoticeFailed,
	/// The administrator queried this trail. Local only.
	AuditQueried,
}

impl AuditKind {
	pub const ALL: [AuditKind; 12] = [
		Self::LoginSucceeded,
		Self::LoginBlocked,
		Self::CredentialsRejected,
		Self::TotpRejected,
		Self::EmailCodeRejected,
		Self::BackupCodeRejected,
		Self::FactorEnrolled,
		Self::BackupCodesIssued,
		Self::PasswordChanged,
		Self::SessionClosed,
		Self::NoticeFailed,
		Self::AuditQueried,
	];

	/// Stable literal: the one of the API, the storage and the outbox.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::LoginSucceeded => "login_succeeded",
			Self::LoginBlocked => "login_blocked",
			Self::CredentialsRejected => "credentials_rejected",
			Self::TotpRejected => "totp_rejected",
			Self::EmailCodeRejected => "email_code_rejected",
			Self::BackupCodeRejected => "backup_code_rejected",
			Self::FactorEnrolled => "factor_enrolled",
			Self::BackupCodesIssued => "backup_codes_issued",
			Self::PasswordChanged => "password_changed",
			Self::SessionClosed => "session_closed",
			Self::NoticeFailed => "notice_failed",
			Self::AuditQueried => "audit_queried",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
	}

	/// Is it published through the outbox towards `audit-and-security`
	/// (FR-106, BR-034)?
	pub fn is_published(&self) -> bool {
		!matches!(
			self,
			Self::CredentialsRejected
				| Self::TotpRejected
				| Self::NoticeFailed
				| Self::AuditQueried
		)
	}
}

/// A cause literal: lowercase letters, digits and underscores, up to 64.
fn valid_cause(raw: &str) -> bool {
	!raw.is_empty()
		&& raw.len() <= 64
		&& raw
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A `client_id` as `authorization` hands it over: visible characters only.
fn valid_client_id(raw: &str) -> bool {
	!raw.is_empty()
		&& raw.len() <= 128
		&& raw.chars().all(|c| !c.is_control() && !c.is_whitespace())
}

/// An audit event already built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthnAuditEvent {
	kind: AuditKind,
	subject: Option<Subject>,
	client_id: Option<String>,
	sid: Option<SessionId>,
	cause: Option<String>,
	administrator: Option<AdministratorId>,
	ip: Option<SourceIp>,
	user_agent: Option<UserAgent>,
	occurred_at: Timestamp,
	source_event_id: Option<String>,
}

impl AuthnAuditEvent {
	/// A fact of the request `context` at `occurred_at`.
	pub fn new(kind: AuditKind, context: &RequestContext, occurred_at: Timestamp) -> Self {
		Self {
			kind,
			subject: None,
			client_id: None,
			sid: None,
			cause: None,
			administrator: None,
			ip: context.ip(),
			user_agent: context.user_agent().cloned(),
			occurred_at,
			source_event_id: None,
		}
	}

	/// The administrator queried the trail; `subject` is the `sub` of the
	/// filter, if any (no other filter value is kept).
	pub fn audit_queried(
		administrator: AdministratorId,
		subject: Option<Subject>,
		context: &RequestContext,
		occurred_at: Timestamp,
	) -> Self {
		Self {
			subject,
			administrator: Some(administrator),
			..Self::new(AuditKind::AuditQueried, context, occurred_at)
		}
	}

	pub fn with_subject(mut self, subject: &Subject) -> Self {
		self.subject = Some(subject.clone());
		self
	}

	/// The `client_id` of the pending request. A value that is not a visible
	/// token is dropped.
	pub fn with_client(mut self, client_id: Option<&str>) -> Self {
		self.client_id = client_id
			.filter(|raw| valid_client_id(raw))
			.map(str::to_owned);
		self
	}

	pub fn with_session(mut self, sid: &SessionId) -> Self {
		self.sid = Some(sid.clone());
		self
	}

	/// The cause literal (close cause, purpose, notice or factor). Anything
	/// that is not a short `snake_case` literal is dropped.
	pub fn with_cause(mut self, cause: &str) -> Self {
		self.cause = valid_cause(cause).then(|| cause.to_owned());
		self
	}

	/// The same fact as a lockout: the failure that blocked the pair.
	pub fn blocked(&self) -> Self {
		Self {
			kind: AuditKind::LoginBlocked,
			cause: None,
			source_event_id: None,
			..self.clone()
		}
	}

	/// Rehydration from what is stored.
	pub fn restore(stored: StoredAuditEvent) -> Self {
		Self {
			kind: stored.kind,
			subject: stored.subject,
			client_id: stored.client_id,
			sid: stored.sid,
			cause: stored.cause,
			administrator: stored.administrator,
			ip: stored.ip,
			user_agent: stored.user_agent,
			occurred_at: stored.occurred_at,
			source_event_id: stored.source_event_id,
		}
	}

	/// Links the event with its outbox message (FR-106): same identifier.
	pub fn with_source_event_id(mut self, id: &str) -> Self {
		self.source_event_id = Some(id.to_owned());
		self
	}

	pub fn kind(&self) -> AuditKind {
		self.kind
	}

	pub fn subject(&self) -> Option<&Subject> {
		self.subject.as_ref()
	}

	pub fn client_id(&self) -> Option<&str> {
		self.client_id.as_deref()
	}

	pub fn sid(&self) -> Option<&SessionId> {
		self.sid.as_ref()
	}

	pub fn cause(&self) -> Option<&str> {
		self.cause.as_deref()
	}

	pub fn administrator(&self) -> Option<&AdministratorId> {
		self.administrator.as_ref()
	}

	pub fn ip(&self) -> Option<SourceIp> {
		self.ip
	}

	pub fn user_agent(&self) -> Option<&UserAgent> {
		self.user_agent.as_ref()
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	/// Identifier of the event in the outbox, if it was published.
	pub fn source_event_id(&self) -> Option<&str> {
		self.source_event_id.as_deref()
	}
}

/// What is stored of an event.
pub struct StoredAuditEvent {
	pub kind: AuditKind,
	pub subject: Option<Subject>,
	pub client_id: Option<String>,
	pub sid: Option<SessionId>,
	pub cause: Option<String>,
	pub administrator: Option<AdministratorId>,
	pub ip: Option<SourceIp>,
	pub user_agent: Option<UserAgent>,
	pub occurred_at: Timestamp,
	pub source_event_id: Option<String>,
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sub() -> Subject {
		Subject::restore("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01").unwrap()
	}

	// Decision 3: the failures identity already publishes are never
	// published here; the rest of FR-106 is.
	#[test]
	fn only_the_documented_kinds_are_published() {
		let published: Vec<&str> = AuditKind::ALL
			.into_iter()
			.filter(AuditKind::is_published)
			.map(|kind| kind.as_str())
			.collect();
		assert_eq!(
			published,
			[
				"login_succeeded",
				"login_blocked",
				"email_code_rejected",
				"backup_code_rejected",
				"factor_enrolled",
				"backup_codes_issued",
				"password_changed",
				"session_closed",
			]
		);
		for local in [
			AuditKind::CredentialsRejected,
			AuditKind::TotpRejected,
			AuditKind::NoticeFailed,
			AuditKind::AuditQueried,
		] {
			assert!(!local.is_published(), "{local:?}");
		}
	}

	#[test]
	fn every_literal_parses_back_and_unknown_ones_do_not() {
		for kind in AuditKind::ALL {
			assert_eq!(AuditKind::parse(kind.as_str()), Some(kind));
		}
		for bad in ["", "Login_Succeeded", "login-succeeded", "session_created"] {
			assert_eq!(AuditKind::parse(bad), None, "{bad}");
		}
	}

	// FR-086: the event takes IP and agent from the context
	#[test]
	fn the_event_takes_the_ip_and_the_agent_from_the_context() {
		let ip = SourceIp::new("203.0.113.7".parse().unwrap());
		let context = RequestContext::none().with_ip(ip).with_user_agent("curl/8");
		let event = AuthnAuditEvent::new(
			AuditKind::LoginSucceeded,
			&context,
			Timestamp::from_epoch_secs(5),
		)
		.with_subject(&sub())
		.with_client(Some("app-web"))
		.with_session(&SessionId::generate().unwrap());
		assert_eq!(event.ip(), Some(ip));
		assert_eq!(event.user_agent().unwrap().as_str(), "curl/8");
		assert_eq!(event.client_id(), Some("app-web"));
		assert!(event.sid().is_some());
		let bare = AuthnAuditEvent::new(
			AuditKind::CredentialsRejected,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(5),
		);
		assert_eq!(
			(bare.ip(), bare.user_agent(), bare.subject()),
			(None, None, None)
		);
	}

	#[test]
	fn a_cause_or_client_that_is_not_a_clean_token_is_dropped() {
		let base = || {
			AuthnAuditEvent::new(
				AuditKind::SessionClosed,
				&RequestContext::none(),
				Timestamp::from_epoch_secs(1),
			)
		};
		assert_eq!(
			base().with_cause("password_recovery").cause(),
			Some("password_recovery")
		);
		for bad in ["", "Logout", "a b", "x\n", &"a".repeat(65)] {
			assert_eq!(base().with_cause(bad).cause(), None, "{bad:?}");
		}
		assert_eq!(base().with_client(Some("a b")).client_id(), None);
		assert_eq!(base().with_client(Some("")).client_id(), None);
		assert_eq!(base().with_client(None).client_id(), None);
	}

	#[test]
	fn a_lockout_keeps_the_origin_of_the_failure_without_its_cause() {
		let failure = AuthnAuditEvent::new(
			AuditKind::EmailCodeRejected,
			&RequestContext::none().with_user_agent("ua"),
			Timestamp::from_epoch_secs(9),
		)
		.with_subject(&sub())
		.with_cause("recovery")
		.with_source_event_id("x");
		let blocked = failure.blocked();
		assert_eq!(blocked.kind(), AuditKind::LoginBlocked);
		assert_eq!(blocked.subject(), Some(&sub()));
		assert_eq!(blocked.cause(), None);
		assert_eq!(blocked.source_event_id(), None);
		assert_eq!(blocked.occurred_at(), failure.occurred_at());
	}

	#[test]
	fn a_query_event_has_the_administrator_and_is_not_published() {
		let event = AuthnAuditEvent::audit_queried(
			AdministratorId::parse("admin-1").unwrap(),
			None,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		assert_eq!(event.kind(), AuditKind::AuditQueried);
		assert!(event.administrator().is_some());
		assert!(!event.kind().is_published());
	}
}
