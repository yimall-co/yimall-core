//! `authentication` runs in the same service: its sign-in screens are the entry
//! of the interaction. The path is the one of that context, written here so
//! this one does not import its interface.

use crate::authorization::application::ports::InteractionEntry;
use crate::authorization::domain::PendingRequestId;

pub struct SignInScreens;

impl InteractionEntry for SignInScreens {
	fn authentication_location(&self, id: &PendingRequestId) -> String {
		format!("/signin/requests/{}", id.expose())
	}

	fn logout_location(&self, id: &PendingRequestId) -> String {
		format!("/signin/logout?request={}", id.expose())
	}
}
