//! Hand-off to the login and consent orchestration (FR-032).

use crate::authorization::domain::PendingRequestId;

/// Where the browser goes, once a request is pending, to be authenticated.
pub trait InteractionEntry: Send + Sync {
	/// `authentication` reads the pending request by this identifier.
	fn authentication_location(&self, id: &PendingRequestId) -> String;
	/// `authentication` confirms and closes the session (FR-100, FR-101).
	fn logout_location(&self, id: &PendingRequestId) -> String;
	/// Where a logout ends when there is nowhere registered to go back to
	/// (FR-104).
	fn signed_out_location(&self) -> String;
}
