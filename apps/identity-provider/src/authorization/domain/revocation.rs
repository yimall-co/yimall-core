//! Why and what is revoked (FR-116).

use super::{AccountState, ClientId, CodeHash, FamilyId, SessionId, Subject};
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevocationCause {
	/// The client asked for it (RFC 7009).
	ClientRequest,
	Administrator,
	ClientSuspension,
	/// With the reached state only when `identity-and-accounts` says it; the
	/// session-closed notice of `authentication` carries none (FR-140).
	AccountDeactivation(Option<AccountState>),
	Logout,
	PasswordRecovery,
	PasswordChange,
	SessionExpiration,
	GrantRevocation,
	CodeReuse,
	RefreshTokenReuse,
}

impl RevocationCause {
	/// Stable literal for storage and events.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::ClientRequest => "client_request",
			Self::Administrator => "administrator",
			Self::ClientSuspension => "client_suspension",
			Self::AccountDeactivation(_) => "account_deactivation",
			Self::Logout => "logout",
			Self::PasswordRecovery => "password_recovery",
			Self::PasswordChange => "password_change",
			Self::SessionExpiration => "session_expiration",
			Self::GrantRevocation => "grant_revocation",
			Self::CodeReuse => "code_reuse",
			Self::RefreshTokenReuse => "refresh_token_reuse",
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revocation {
	pub cause: RevocationCause,
	pub at: Timestamp,
}

/// The set of codes, access tokens and families a bulk revocation reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevocationScope {
	/// FR-110.
	Client(ClientId),
	/// What a client held up to the instant of its suspension (FR-106,
	/// decision D-05).
	ClientUpTo(ClientId, Timestamp),
	/// FR-107, FR-111.
	User(Subject),
	/// A consent grant: the pair (`sub`, `client_id`) (FR-136).
	Grant { sub: Subject, client_id: ClientId },
	/// Everything issued in a session (FR-102, FR-126, BR-015).
	Session(SessionId),
	/// Everything issued with a code (FR-059).
	Code(CodeHash),
	/// A family and its access tokens (FR-064, FR-089).
	Family(FamilyId),
}

/// The links of a stored code, token or family that a scope matches on.
#[derive(Debug, Clone, Copy)]
pub struct TokenLinks<'a> {
	pub client_id: &'a ClientId,
	pub sub: Option<&'a Subject>,
	pub sid: Option<&'a SessionId>,
	pub code: Option<&'a CodeHash>,
	pub family: Option<&'a FamilyId>,
	/// When the code, token or family was created.
	pub issued_at: Timestamp,
}

impl RevocationScope {
	pub fn covers(&self, links: TokenLinks<'_>) -> bool {
		match self {
			Self::Client(client) => links.client_id == client,
			Self::ClientUpTo(client, mark) => {
				links.client_id == client && !mark.is_before(links.issued_at)
			}
			Self::User(sub) => links.sub == Some(sub),
			Self::Grant { sub, client_id } => {
				links.sub == Some(sub) && links.client_id == client_id
			}
			Self::Session(sid) => links.sid == Some(sid),
			Self::Code(code) => links.code == Some(code),
			Self::Family(family) => links.family == Some(family),
		}
	}
}
