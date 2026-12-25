//! Anti-corruption port over the sessions `authentication` keeps, and the
//! inbound notice that one ended.

use std::fmt;

use async_trait::async_trait;

use crate::authorization::domain::{RevocationCause, SessionId, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// The cookies the browser presented, as name and value. Credentials: `Debug`
/// is redacted. Only the adapter knows which ones are session cookies.
#[derive(Clone, Default)]
pub struct PresentedCookies(pub Vec<(String, String)>);

impl fmt::Debug for PresentedCookies {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("PresentedCookies(<redacted>)")
	}
}

#[async_trait]
pub trait BrowserSessions: Send + Sync {
	/// The user of the valid session `sid` if one of the cookies opens it
	/// (decision D-01); `None` if none does or the session is no longer valid.
	async fn owner(
		&self,
		sid: &SessionId,
		cookies: &PresentedCookies,
		now: Timestamp,
	) -> Result<Option<Subject>, DomainError>;
}

/// FR-102, FR-126: what `authentication` notifies when a session ends. It must
/// be idempotent (the notice is delivered at least once) and confirm only once
/// the tokens of the session are revoked.
#[async_trait]
pub trait SessionEnded: Send + Sync {
	async fn session_ended(
		&self,
		sid: &SessionId,
		cause: RevocationCause,
	) -> Result<(), DomainError>;
}
