//! `authentication`: does a slot cookie of the browser open the session that
//! was delivered? (decision D-01). It reads the committed sessions through the
//! query port of that context; a closed or expired session is not found.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authentication::application::ports::SessionQueries;
use crate::authentication::domain::{SessionCookie, SessionSlot, SlotCookie};
use crate::authorization::application::ports::{BrowserSessions, PresentedCookies};
use crate::authorization::domain::{SessionId, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// The session cookie of a slot is this prefix and the slot number; written
/// here so this context does not import the interface of `authentication`.
const SESSION_COOKIE_PREFIX: &str = "__Host-idp_session_";

pub struct AuthenticationSessions(Arc<dyn SessionQueries>);

impl AuthenticationSessions {
	pub fn new(sessions: Arc<dyn SessionQueries>) -> Self {
		Self(sessions)
	}
}

fn slot_cookies(cookies: &PresentedCookies) -> Vec<SlotCookie> {
	SessionSlot::ALL
		.into_iter()
		.filter_map(|slot| {
			let name = format!("{SESSION_COOKIE_PREFIX}{}", slot.index());
			cookies
				.0
				.iter()
				.find(|(candidate, _)| *candidate == name)
				.and_then(|(_, value)| SessionCookie::parse(value))
				.map(|cookie| SlotCookie::new(slot, cookie.hash()))
		})
		.collect()
}

#[async_trait]
impl BrowserSessions for AuthenticationSessions {
	async fn owner(
		&self,
		sid: &SessionId,
		cookies: &PresentedCookies,
		now: Timestamp,
	) -> Result<Option<Subject>, DomainError> {
		let cookies = slot_cookies(cookies);
		if cookies.is_empty() {
			return Ok(None);
		}
		let sessions = self
			.0
			.valid_sessions_of_cookies(&cookies, now)
			.await
			.map_err(|_| DomainError::unavailable("authentication did not answer"))?;
		sessions
			.into_iter()
			.find(|session| session.sid.as_str() == sid.as_str())
			.map(|session| {
				Subject::parse(session.sub.as_str())
					.map_err(|_| DomainError::unavailable("authentication returned a bad sub"))
			})
			.transpose()
	}
}
