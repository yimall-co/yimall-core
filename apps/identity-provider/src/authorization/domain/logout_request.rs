//! A logout asked by a client, waiting for the user to confirm it in
//! `authentication` (FR-098 to FR-104, decision D-07).

use super::{
	BrowserBindingHash, ClientId, InvalidValue, PENDING_REQUEST_SECS, PendingError,
	PendingRequestHash, RedirectUri, State, Subject,
};
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutRequestData {
	pub id: PendingRequestHash,
	/// Cookie of the browser that asked (as decision D-01).
	pub browser: BrowserBindingHash,
	/// The identified client, if any.
	pub client_id: Option<ClientId>,
	/// Only a URI registered for that client (FR-103).
	pub redirect_uri: Option<RedirectUri>,
	pub state: Option<State>,
	/// `sub` of the `id_token_hint` (FR-101).
	pub sub: Option<Subject>,
	pub logout_hint: Option<String>,
	pub created_at: Timestamp,
	/// Set when `authentication` closed the session, or found none to close.
	pub done_at: Option<Timestamp>,
	/// Set once the browser got its answer.
	pub completed_at: Option<Timestamp>,
}

/// Aggregate: it answers the client at most once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutRequest {
	data: LogoutRequestData,
}

impl LogoutRequest {
	pub fn open(data: LogoutRequestData) -> Self {
		Self { data }
	}

	/// Rehydration: structural invariants only.
	pub fn restore(data: LogoutRequestData) -> Result<Self, InvalidValue> {
		if data.redirect_uri.is_some() && data.client_id.is_none() {
			return Err(InvalidValue("logout request without client"));
		}
		Ok(Self { data })
	}

	pub fn data(&self) -> &LogoutRequestData {
		&self.data
	}

	/// Lives as long as a pending request (BR-026).
	pub fn is_alive_at(&self, now: Timestamp) -> bool {
		now.is_before(self.data.created_at.plus_secs(PENDING_REQUEST_SECS))
	}

	pub fn is_open_at(&self, now: Timestamp) -> bool {
		self.is_alive_at(now) && self.data.completed_at.is_none()
	}

	/// What `authentication` reports; repeating it changes nothing.
	pub fn mark_done(&mut self, now: Timestamp) -> Result<(), PendingError> {
		self.ensure_open(now)?;
		self.data.done_at.get_or_insert(now);
		Ok(())
	}

	/// The browser is answered, once and only after the logout proceeded.
	pub fn complete(&mut self, now: Timestamp) -> Result<(), PendingError> {
		self.ensure_open(now)?;
		if self.data.done_at.is_none() {
			return Err(PendingError::NotAuthenticated);
		}
		self.data.completed_at = Some(now);
		Ok(())
	}

	fn ensure_open(&self, now: Timestamp) -> Result<(), PendingError> {
		if !self.is_alive_at(now) {
			Err(PendingError::Expired)
		} else if self.data.completed_at.is_some() {
			Err(PendingError::Completed)
		} else {
			Ok(())
		}
	}
}
