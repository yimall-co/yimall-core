//! Read side of the sessions (CQRS-lite, ADR-002): queries without mutation
//! take no row locks and see the **committed** state.

use async_trait::async_trait;

use crate::authentication::domain::{
	Acr, BrowserIdHash, Session, SessionCookieHash, SessionId, SessionSlot, SlotCookie, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Read model of a session: what the decisions of login and SSO need. It
/// carries no cookie hash, IP or user agent. The browser hash is only for the
/// advisory lock of the use cases that mutate the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionView {
	pub sid: SessionId,
	pub sub: Subject,
	pub browser: BrowserIdHash,
	pub slot: SessionSlot,
	pub auth_time: Timestamp,
	pub acr: Acr,
	pub remember: bool,
	pub created_at: Timestamp,
	pub last_seen_at: Timestamp,
	pub expires_at: Timestamp,
}

impl SessionView {
	pub fn of(session: &Session) -> Self {
		Self {
			sid: session.sid().clone(),
			sub: session.sub().clone(),
			browser: session.browser().clone(),
			slot: session.slot(),
			auth_time: session.auth_time(),
			acr: session.acr(),
			remember: session.remember(),
			created_at: session.created_at(),
			last_seen_at: session.last_seen_at(),
			expires_at: session.expires_at(),
		}
	}
}

#[async_trait]
pub trait SessionQueries: Send + Sync {
	/// The valid session (not closed, not expired at `now`) with that cookie.
	async fn find_valid_by_cookie(
		&self,
		cookie: &SessionCookieHash,
		now: Timestamp,
	) -> Result<Option<SessionView>, DomainError>;

	/// The valid sessions opened by the slot cookies the browser presents,
	/// oldest first (SSO and account selection, FR-010, FR-011, decision 12).
	/// A cookie opens a session only with its own slot; unknown, closed and
	/// expired ones are ignored without telling which. The browser cookie plays
	/// no part here: it never locates a session.
	async fn valid_sessions_of_cookies(
		&self,
		cookies: &[SlotCookie],
		now: Timestamp,
	) -> Result<Vec<SessionView>, DomainError>;

	/// Is the browser known for the account at `now` (FR-073)?
	async fn is_known_browser(
		&self,
		sub: &Subject,
		browser: &BrowserIdHash,
		now: Timestamp,
	) -> Result<bool, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn SessionQueries>();
	}
}
