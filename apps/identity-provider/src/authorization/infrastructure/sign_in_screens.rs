//! The screens of `identity-web`, on the same origin (ADR-006), are the entry of
//! the interaction. They ask `authentication` what to show.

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

	fn signed_out_location(&self) -> String {
		"/signin/signed-out".to_owned()
	}
}
