//! Audit facts of the context (FR-048, FR-049): immutable, kept indefinitely
//! and free of tokens, cookies and request identifiers (NFR-009, NFR-010).

use std::net::IpAddr;

use super::{ClientId, GrantChange, GrantEvent, GrantKey, Permissions, RevocationCause, Subject};
use crate::shared_kernel::Timestamp;

const MAX_USER_AGENT_CHARS: usize = 512;

/// `User-Agent` of a request, cut and without control characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAgent(String);

impl UserAgent {
	/// `None` if nothing readable is left.
	pub fn new(raw: &str) -> Option<Self> {
		let clean: String = raw
			.chars()
			.filter(|c| !c.is_control())
			.take(MAX_USER_AGENT_CHARS)
			.collect();
		(!clean.is_empty()).then_some(Self(clean))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Where the request that caused the fact came from; empty for a notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestContext {
	pub ip: Option<IpAddr>,
	pub user_agent: Option<UserAgent>,
}

/// Who did it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
	User(Subject),
	Administrator(Subject),
	ClientRegistry,
	IdentityAndAccounts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
	User,
	Administrator,
	ClientRevoked,
	AccountDeleted,
	TrustLevelChange,
}

impl Cause {
	pub const ALL: [Self; 5] = [
		Self::User,
		Self::Administrator,
		Self::ClientRevoked,
		Self::AccountDeleted,
		Self::TrustLevelChange,
	];

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::User => "user",
			Self::Administrator => "administrator",
			Self::ClientRevoked => "client_revoked",
			Self::AccountDeleted => "account_deleted",
			Self::TrustLevelChange => "trust_level_change",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|cause| cause.as_str() == raw)
	}
}

impl From<RevocationCause> for Cause {
	fn from(cause: RevocationCause) -> Self {
		match cause {
			RevocationCause::User => Self::User,
			RevocationCause::Administrator => Self::Administrator,
			RevocationCause::ClientRevoked => Self::ClientRevoked,
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditKind {
	GrantCreated,
	GrantExtended,
	ConsentRejected,
	GrantRevoked,
	GrantTrimmed,
	GrantDeleted,
	AdminGrantsQueried,
	AdminAuditQueried,
}

impl AuditKind {
	pub const ALL: [Self; 8] = [
		Self::GrantCreated,
		Self::GrantExtended,
		Self::ConsentRejected,
		Self::GrantRevoked,
		Self::GrantTrimmed,
		Self::GrantDeleted,
		Self::AdminGrantsQueried,
		Self::AdminAuditQueried,
	];

	/// Stable name for the API, the storage and the outbox.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::GrantCreated => "grant_created",
			Self::GrantExtended => "grant_extended",
			Self::ConsentRejected => "consent_rejected",
			Self::GrantRevoked => "grant_revoked",
			Self::GrantTrimmed => "grant_trimmed",
			Self::GrantDeleted => "grant_deleted",
			Self::AdminGrantsQueried => "admin_grants_queried",
			Self::AdminAuditQueried => "admin_audit_queried",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
	}

	/// BR-017: the ones `audit-and-security` receives.
	pub fn is_published(&self) -> bool {
		matches!(
			self,
			Self::GrantRevoked | Self::GrantTrimmed | Self::GrantDeleted
		)
	}
}

/// The fields of FR-049.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEventData {
	pub kind: AuditKind,
	/// Of a query, the filter it used.
	pub sub: Option<Subject>,
	/// Of a query, the filter it used.
	pub client_id: Option<ClientId>,
	pub permissions: Permissions,
	pub cause: Option<Cause>,
	pub actor: Actor,
	pub context: RequestContext,
	pub occurred_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent(AuditEventData);

impl AuditEvent {
	pub fn of_grant(event: GrantEvent, actor: Actor, context: &RequestContext) -> Self {
		let (kind, cause) = match event.change {
			GrantChange::Created => (AuditKind::GrantCreated, None),
			GrantChange::Extended => (AuditKind::GrantExtended, None),
			GrantChange::Revoked(cause) => (AuditKind::GrantRevoked, Some(cause.into())),
			GrantChange::Trimmed => (AuditKind::GrantTrimmed, Some(Cause::TrustLevelChange)),
			GrantChange::DeletedWithAccount => {
				(AuditKind::GrantDeleted, Some(Cause::AccountDeleted))
			}
		};
		Self(AuditEventData {
			kind,
			sub: Some(event.key.sub),
			client_id: Some(event.key.client_id),
			permissions: event.affected,
			cause,
			actor,
			context: context.clone(),
			occurred_at: event.at,
		})
	}

	/// The user said no to `asked` (FR-020).
	pub fn rejected(
		key: &GrantKey,
		asked: Permissions,
		context: &RequestContext,
		at: Timestamp,
	) -> Self {
		Self(AuditEventData {
			kind: AuditKind::ConsentRejected,
			sub: Some(key.sub.clone()),
			client_id: Some(key.client_id.clone()),
			permissions: asked,
			cause: None,
			actor: Actor::User(key.sub.clone()),
			context: context.clone(),
			occurred_at: at,
		})
	}

	pub fn grants_queried(
		administrator: Subject,
		sub: Option<Subject>,
		client_id: Option<ClientId>,
		context: &RequestContext,
		at: Timestamp,
	) -> Self {
		Self::queried(
			AuditKind::AdminGrantsQueried,
			administrator,
			(sub, client_id),
			context,
			at,
		)
	}

	pub fn audit_queried(
		administrator: Subject,
		sub: Option<Subject>,
		context: &RequestContext,
		at: Timestamp,
	) -> Self {
		Self::queried(
			AuditKind::AdminAuditQueried,
			administrator,
			(sub, None),
			context,
			at,
		)
	}

	fn queried(
		kind: AuditKind,
		administrator: Subject,
		(sub, client_id): (Option<Subject>, Option<ClientId>),
		context: &RequestContext,
		at: Timestamp,
	) -> Self {
		Self(AuditEventData {
			kind,
			sub,
			client_id,
			permissions: Permissions::default(),
			cause: None,
			actor: Actor::Administrator(administrator),
			context: context.clone(),
			occurred_at: at,
		})
	}

	/// Rehydration.
	pub fn restore(data: AuditEventData) -> Self {
		Self(data)
	}

	pub fn data(&self) -> &AuditEventData {
		&self.0
	}

	pub fn kind(&self) -> AuditKind {
		self.0.kind
	}

	pub fn permissions(&self) -> &Permissions {
		&self.0.permissions
	}

	pub fn cause(&self) -> Option<Cause> {
		self.0.cause
	}

	pub fn actor(&self) -> &Actor {
		&self.0.actor
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.0.occurred_at
	}

	pub fn is_published(&self) -> bool {
		self.0.kind.is_published()
	}
}
