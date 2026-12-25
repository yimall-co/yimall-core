//! Audit facts of the context (FR-115 to FR-118, FR-138 to FR-140). Immutable,
//! kept indefinitely (BR-023) and free of token values, hashes, secrets and
//! `code_verifier` (NFR-004).

use std::net::IpAddr;

use super::{ClientId, IssuedToken, RevocationCause, RevokedToken, ScopeSet, Subject, TokenKind};
use crate::shared_kernel::Timestamp;

/// Data of the request that caused the fact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditContext {
	pub ip: Option<IpAddr>,
	/// Links the revocation of a password change with the change.
	pub correlation_id: Option<String>,
}

/// Reason of a security rejection (FR-117).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectionReason {
	CodeReuse,
	RefreshReuse,
	PkceFailed,
	ClientAuthenticationFailed,
	RateLimited,
}

impl RejectionReason {
	/// The event types `audit-and-security` receives.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::CodeReuse => "code_reuse",
			Self::RefreshReuse => "refresh_reuse",
			Self::PkceFailed => "pkce_failed",
			Self::ClientAuthenticationFailed => "client_authentication_failed",
			Self::RateLimited => "token_rate_limited",
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminOperation {
	Query,
	Revoke,
}

/// Filter of the administration API (FR-110 to FR-112).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenFilter {
	Client(ClientId),
	User(Subject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditFact {
	Issued(IssuedToken),
	/// An authorization code (FR-043). It has no identifier: neither the code
	/// nor its digest goes to the trail. Local only (FR-138 does not publish it).
	CodeIssued {
		client_id: ClientId,
		sub: Subject,
		scopes: ScopeSet,
		audience: Vec<String>,
	},
	/// The tokens of one user (or of no user) revoked together for one cause.
	Revoked {
		cause: RevocationCause,
		sub: Option<Subject>,
		tokens: Vec<RevokedToken>,
	},
	Rejected {
		reason: RejectionReason,
		/// The `client_id` received, whatever it is.
		client_id: Option<String>,
	},
	AdministratorOperation {
		administrator: String,
		operation: AdminOperation,
		filter: TokenFilter,
	},
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
	fact: AuditFact,
	occurred_at: Timestamp,
	context: AuditContext,
}

impl AuditEvent {
	pub fn new(fact: AuditFact, occurred_at: Timestamp, context: &AuditContext) -> Self {
		Self {
			fact,
			occurred_at,
			context: context.clone(),
		}
	}

	/// One event per user and cause, so each published event has one `sub`
	/// with all its affected `client_id` (FR-139).
	pub fn revocations(tokens: Vec<RevokedToken>, context: &AuditContext) -> Vec<Self> {
		let mut groups: Vec<(RevocationCause, Option<Subject>, Vec<RevokedToken>)> = Vec::new();
		for token in tokens {
			match groups
				.iter_mut()
				.find(|(cause, sub, _)| *cause == token.cause && *sub == token.sub)
			{
				Some((_, _, group)) => group.push(token),
				None => groups.push((token.cause, token.sub.clone(), vec![token])),
			}
		}
		groups
			.into_iter()
			.map(|(cause, sub, tokens)| {
				let at = tokens[0].at;
				Self::new(AuditFact::Revoked { cause, sub, tokens }, at, context)
			})
			.collect()
	}

	pub fn event_type(&self) -> String {
		match &self.fact {
			AuditFact::Issued(token) => match token.kind {
				TokenKind::Access => "access_token_issued",
				TokenKind::Id => "id_token_issued",
				TokenKind::Refresh => "refresh_token_issued",
			}
			.to_owned(),
			AuditFact::CodeIssued { .. } => "authorization_code_issued".to_owned(),
			AuditFact::Revoked { cause, .. } => format!("tokens_revoked_{}", cause.as_str()),
			AuditFact::Rejected { reason, .. } => reason.as_str().to_owned(),
			AuditFact::AdministratorOperation { operation, .. } => match operation {
				AdminOperation::Query => "admin_tokens_queried",
				AdminOperation::Revoke => "admin_tokens_revoked",
			}
			.to_owned(),
		}
	}

	/// Revocations and rejections also go to the outbox (FR-138, BR-031).
	pub fn is_published(&self) -> bool {
		matches!(
			self.fact,
			AuditFact::Revoked { .. } | AuditFact::Rejected { .. }
		)
	}

	pub fn fact(&self) -> &AuditFact {
		&self.fact
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	pub fn context(&self) -> &AuditContext {
		&self.context
	}
}
