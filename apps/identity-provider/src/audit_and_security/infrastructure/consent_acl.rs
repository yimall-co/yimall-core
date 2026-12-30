//! Anti-corruption layer over `consent-and-grants`: which clients have a
//! current grant of a user (BR-015; FR-055 of that context). In process, by
//! typed identifiers; no schema is crossed.

use std::time::Duration;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{ClientMembershipQuery, MembershipError};
use crate::audit_and_security::domain::{ClientId, Subject};
use crate::consent_and_grants::application::GrantMembership;
use crate::consent_and_grants::domain as consent;

/// Deadline of each query (BR-025).
pub const CONSENT_TIMEOUT: Duration = Duration::from_secs(2);

pub struct ConsentClientMembership(GrantMembership);

impl ConsentClientMembership {
	pub fn new(membership: GrantMembership) -> Self {
		Self(membership)
	}
}

#[async_trait]
impl ClientMembershipQuery for ConsentClientMembership {
	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, MembershipError> {
		// An account that context could never have a grant of.
		let Ok(sub) = consent::Subject::parse(sub.as_str()) else {
			return Ok(Vec::new());
		};
		tokio::time::timeout(CONSENT_TIMEOUT, self.0.clients_of(&sub))
			.await
			.map_err(|_| MembershipError)?
			.map_err(|_| MembershipError)?
			.iter()
			.map(|client| ClientId::parse(client.as_str()).map_err(|_| MembershipError))
			.collect()
	}
}
