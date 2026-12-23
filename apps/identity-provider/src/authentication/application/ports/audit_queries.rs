//! Query port of the audit trail (US-013, FR-087, BR-028).

use async_trait::async_trait;

use crate::authentication::domain::{AuditKind, AuthnAuditEvent, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// Events per page (FR-087, BR-028).
pub const AUDIT_PAGE_SIZE: usize = 100;

/// Combinable filters already validated: an event matches if it matches all
/// of those sent. The range includes both ends (FR-087: `sub`, type and date
/// range; nothing else is a filter).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditEventFilter {
	pub kind: Option<AuditKind>,
	pub subject: Option<Subject>,
	pub from: Option<Timestamp>,
	pub to: Option<Timestamp>,
}

/// A page: up to [`AUDIT_PAGE_SIZE`] events, newest first (equal instants: the
/// last recorded first).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEventPage {
	pub events: Vec<AuthnAuditEvent>,
	pub has_more: bool,
}

/// Reads of the trail (CQRS-lite: no transaction, no lock).
#[async_trait]
pub trait AuditQueries: Send + Sync {
	/// Page `page` (starts at 1) of the events that match `filter`.
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AuditQueries>();
	}
}
