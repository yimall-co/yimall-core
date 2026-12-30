//! Which clients have a grant of a user, for `audit-and-security` (FR-055).

use std::sync::Arc;

use super::ports::GrantQueries;
use crate::consent_and_grants::domain::{ClientId, Subject};
use crate::shared_kernel::DomainError;

pub struct GrantMembership(Arc<dyn GrantQueries>);

impl GrantMembership {
	pub fn new(grants: Arc<dyn GrantQueries>) -> Self {
		Self(grants)
	}

	/// An error means the answer is unknown.
	pub async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		self.0.clients_of(sub).await
	}
}
