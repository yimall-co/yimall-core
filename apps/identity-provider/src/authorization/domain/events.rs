//! Domain events of the tokens (FR-115, FR-116). The aggregates accumulate
//! them and the application pulls them to build the audit trail. They never
//! carry a token value or its hash.

use super::{ClientId, RevocationCause, ScopeSet, Subject};
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
	Access,
	Id,
	/// Identified by its family.
	Refresh,
}

impl TokenKind {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Access => "access_token",
			Self::Id => "id_token",
			Self::Refresh => "refresh_token",
		}
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedToken {
	pub kind: TokenKind,
	/// The `jti`, or the family identifier for a refresh token.
	pub identifier: String,
	pub client_id: ClientId,
	/// `None` with `client_credentials`.
	pub sub: Option<Subject>,
	pub scopes: ScopeSet,
	pub audience: Vec<String>,
	pub at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedToken {
	pub kind: TokenKind,
	pub identifier: String,
	pub client_id: ClientId,
	pub sub: Option<Subject>,
	pub cause: RevocationCause,
	pub at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenEvent {
	Issued(IssuedToken),
	Revoked(RevokedToken),
}
