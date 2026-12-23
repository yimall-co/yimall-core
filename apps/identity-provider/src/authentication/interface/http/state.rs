//! Shared state of the router.

use std::sync::Arc;

use super::origin::AllowedOrigin;
use crate::authentication::application::{
	LoginFlow, QueryAuthnAuditEvents, RecoveryFlow, SecondFactorFlow,
};

/// Default limit of a request body, in bytes. The wiring passes the value of
/// `IDP_MAX_BODY_BYTES` it uses for the rest of the service.
pub const DEFAULT_MAX_BODY_BYTES: usize = 16 * 1024;

#[derive(Clone)]
pub struct AuthnHttpState {
	pub flow: LoginFlow,
	pub second_factor: SecondFactorFlow,
	/// Password recovery (US-009). Without it the recovery routes answer 503:
	/// closed by default.
	pub recovery: Option<RecoveryFlow>,
	/// Query of the audit trail by the administrator (US-013). Without it the
	/// route answers 503: closed by default.
	pub audit_query: Option<Arc<QueryAuthnAuditEvents>>,
	/// Only this origin may submit state-changing requests (NFR-011).
	pub allowed_origin: AllowedOrigin,
	pub max_body_bytes: usize,
}

impl AuthnHttpState {
	pub fn new(
		flow: LoginFlow,
		second_factor: SecondFactorFlow,
		allowed_origin: AllowedOrigin,
	) -> Self {
		Self {
			flow,
			second_factor,
			recovery: None,
			audit_query: None,
			allowed_origin,
			max_body_bytes: DEFAULT_MAX_BODY_BYTES,
		}
	}

	/// Turns on the password recovery routes (US-009).
	pub fn with_recovery(mut self, recovery: RecoveryFlow) -> Self {
		self.recovery = Some(recovery);
		self
	}

	/// Turns on the query of the audit trail (US-013, FR-087).
	pub fn with_audit_query(mut self, query: QueryAuthnAuditEvents) -> Self {
		self.audit_query = Some(Arc::new(query));
		self
	}

	pub fn with_max_body_bytes(mut self, max_body_bytes: usize) -> Self {
		self.max_body_bytes = max_body_bytes;
		self
	}
}
