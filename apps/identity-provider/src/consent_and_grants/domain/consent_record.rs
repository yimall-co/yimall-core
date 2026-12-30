//! What the user decided on the screen for one pending request (BR-015).

use super::{Permissions, RequestHash, Subject};
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentOutcome {
	/// Everything that was asked, also what was already granted (FR-019).
	Accepted(Permissions),
	Rejected,
}

/// Written once: the first decision is final. It expires with its request, and
/// it is only of the user who decided: `authorization` may deliver another one
/// to the same request (decision C-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentRecord {
	request: RequestHash,
	sub: Subject,
	outcome: ConsentOutcome,
	expires_at: Timestamp,
}

impl ConsentRecord {
	pub fn new(
		request: RequestHash,
		sub: Subject,
		outcome: ConsentOutcome,
		expires_at: Timestamp,
	) -> Self {
		Self {
			request,
			sub,
			outcome,
			expires_at,
		}
	}

	pub fn request(&self) -> &RequestHash {
		&self.request
	}

	pub fn sub(&self) -> &Subject {
		&self.sub
	}

	pub fn outcome(&self) -> &ConsentOutcome {
		&self.outcome
	}

	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}

	pub fn is_alive_at(&self, now: Timestamp) -> bool {
		now.is_before(self.expires_at)
	}
}
