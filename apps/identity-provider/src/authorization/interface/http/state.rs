//! State of the router and the port of the operation log.

use std::sync::Arc;

use crate::authorization::application::StartAuthorization;
use crate::authorization::application::ports::Entropy;

/// Limit of the form body. Well above the 64 KB of `request` (BR-028), so a
/// larger one is answered with `invalid_request_object` (FR-122).
pub const DEFAULT_AUTHORIZE_MAX_BODY_BYTES: usize = 256 * 1024;

/// Operation log (FR-006). It only receives values of this service.
pub trait OperationLog: Send + Sync {
	fn error_page(&self, correlation_id: &str, reason: &str);
}

pub struct StderrOperationLog;

impl OperationLog for StderrOperationLog {
	fn error_page(&self, correlation_id: &str, reason: &str) {
		eprintln!(
			"identity-provider: authorization: error page reason={reason} correlation_id={correlation_id}"
		);
	}
}

#[derive(Clone)]
pub struct AuthorizeHttpState {
	pub authorize: Arc<StartAuthorization>,
	pub entropy: Arc<dyn Entropy>,
	pub log: Arc<dyn OperationLog>,
	pub max_body_bytes: usize,
}

impl AuthorizeHttpState {
	pub fn new(authorize: Arc<StartAuthorization>, entropy: Arc<dyn Entropy>) -> Self {
		Self {
			authorize,
			entropy,
			log: Arc::new(StderrOperationLog),
			max_body_bytes: DEFAULT_AUTHORIZE_MAX_BODY_BYTES,
		}
	}

	pub fn with_log(mut self, log: Arc<dyn OperationLog>) -> Self {
		self.log = log;
		self
	}
}
