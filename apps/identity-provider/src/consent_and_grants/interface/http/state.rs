//! State of the router and the port of the operation log.

use std::sync::Arc;

use super::csrf::AllowedOrigin;
use crate::consent_and_grants::application::ports::Entropy;
use crate::consent_and_grants::application::{AdminGrants, ConsentScreen, UserGrants};

/// Operation log of the error pages. It only receives values of this service,
/// never the identifier of the pending request (NFR-010).
pub trait OperationLog: Send + Sync {
	fn error_page(&self, correlation_id: &str, reason: &str);
}

pub struct StderrOperationLog;

impl OperationLog for StderrOperationLog {
	fn error_page(&self, correlation_id: &str, reason: &str) {
		eprintln!(
			"identity-provider: consent-and-grants: error page reason={reason} correlation_id={correlation_id}"
		);
	}
}

#[derive(Clone)]
pub struct ConsentHttpState {
	pub(super) screen: Arc<ConsentScreen>,
	pub(super) user: Arc<UserGrants>,
	pub(super) admin: Arc<AdminGrants>,
	pub(super) entropy: Arc<dyn Entropy>,
	pub(super) origin: AllowedOrigin,
	pub(super) log: Arc<dyn OperationLog>,
}

impl ConsentHttpState {
	/// `issuer` is the public URL of the Identity Provider: only its origin
	/// can post the form.
	pub fn new(
		screen: ConsentScreen,
		user: UserGrants,
		admin: AdminGrants,
		entropy: Arc<dyn Entropy>,
		issuer: &str,
	) -> Self {
		Self {
			screen: Arc::new(screen),
			user: Arc::new(user),
			admin: Arc::new(admin),
			entropy,
			origin: AllowedOrigin::from_issuer(issuer),
			log: Arc::new(StderrOperationLog),
		}
	}

	pub fn with_log(mut self, log: Arc<dyn OperationLog>) -> Self {
		self.log = log;
		self
	}
}
