//! `authentication`: whose sessions the browser has open (FR-012).

use std::fmt;

use async_trait::async_trait;

use crate::consent_and_grants::domain::Subject;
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
	/// Does one of the cookies open a valid session of `sub`?
	async fn has_session_of(
		&self,
		sub: &Subject,
		cookies: &PresentedCookies,
		now: Timestamp,
	) -> Result<bool, DomainError>;
}
