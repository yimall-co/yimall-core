//! Hand-off to the self-registration of `identity-and-accounts` and the way
//! back (US-016: FR-093, FR-094, FR-095, FR-104, BR-032).
//!
//! `prompt=create` (FR-094) is decided with the rest of the request in
//! `resolve`. Here are the two other entries: the «crear cuenta» link and the
//! return of the browser. Neither creates a session (BR-032) and neither
//! carries data but the pending request, which the browser already holds. The
//! SPEC gives no URL of the registration entry point: the interface only says
//! «hand over» and the wiring decides where (doubt).

use super::flow::{LoginFlow, RequestError};
use super::resolve_request::NextStep;
use crate::authentication::application::ports::PendingRequestId;

impl LoginFlow {
	/// FR-093: the user chose «crear cuenta» in the login. The request must
	/// still exist (FR-002).
	pub async fn start_self_registration(
		&self,
		id: &PendingRequestId,
	) -> Result<NextStep, RequestError> {
		self.load_request(id).await?;
		Ok(NextStep::SelfRegistration)
	}

	/// FR-095, FR-104: the browser comes back from the self-registration (a
	/// verified sign-up or «ya tengo cuenta / iniciar sesión») with the pending
	/// request. The login is shown even if `prompt` contains `create` and even
	/// if the browser has a session, and control is not handed over again.
	/// Nothing is prefilled: the SPEC does not say what the registration hands
	/// back (doubt).
	pub async fn return_from_self_registration(
		&self,
		id: &PendingRequestId,
	) -> Result<NextStep, RequestError> {
		self.load_request(id).await?;
		Ok(NextStep::Login { prefill: None })
	}
}
